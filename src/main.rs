//! Reads the command line and hands the work to the other modules.

mod base64;
mod diff;
mod endpoints;
mod har;
mod infer;
mod typescript;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};

/// Turn a HAR recording into a typed TypeScript client.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Print the JSON API endpoints found in a recording
    List {
        /// The HAR file to read
        file: PathBuf,
    },
    /// Write a typed TypeScript client for the endpoints in a recording
    Generate {
        /// The HAR file to read
        file: PathBuf,
        /// The TypeScript file to write, replacing it if it exists
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Show what changed in the API between two recordings
    ///
    /// Exits with 0 if nothing differs, 1 if something does and 2 on an error.
    Diff {
        /// The earlier HAR file
        old: PathBuf,
        /// The later HAR file
        new: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // For `diff`, 1 already means "something differs", so errors need their own code.
    let error_code = match cli.command {
        Command::Diff { .. } => 2,
        _ => 1,
    };

    match run(cli.command) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Error: {error:?}");
            ExitCode::from(error_code)
        }
    }
}

fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::List { file } => {
            let entries = har::read_entries(&file)?;
            let endpoints = endpoints::collect(&entries);
            io::stdout().write_all(endpoints::render_table(&endpoints).as_bytes())?;
        }
        Command::Generate { file, output } => generate(&file, &output)?,
        Command::Diff { old, new } => return diff(&old, &new),
    }

    Ok(ExitCode::SUCCESS)
}

fn diff(old: &Path, new: &Path) -> Result<ExitCode> {
    let old = infer::collect(&har::read_entries(old)?);
    let new = infer::collect(&har::read_entries(new)?);
    let differences = diff::compare(&old, &new);
    io::stdout().write_all(diff::render(&differences).as_bytes())?;

    Ok(if differences.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn generate(file: &Path, output: &Path) -> Result<()> {
    let entries = har::read_entries(file)?;
    let endpoints = infer::collect(&entries);
    if endpoints.is_empty() {
        bail!("no JSON endpoints found in {}", file.display());
    }
    if is_same_file(file, output) {
        bail!("{} would overwrite the recording", output.display());
    }

    fs::write(output, typescript::render(&endpoints))
        .with_context(|| format!("could not write {}", output.display()))?;
    writeln!(
        io::stdout(),
        "Wrote {} to {}",
        endpoint_count(endpoints.len()),
        output.display()
    )?;
    Ok(())
}

/// True if both paths lead to one file that already exists.
fn is_same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn endpoint_count(count: usize) -> String {
    if count == 1 {
        format!("{count} endpoint")
    } else {
        format!("{count} endpoints")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_endpoint_has_no_s() {
        assert_eq!(endpoint_count(1), "1 endpoint");
        assert_eq!(endpoint_count(8), "8 endpoints");
    }
}
