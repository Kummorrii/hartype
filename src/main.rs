//! Reads the command line and hands the work to the other modules.

mod base64;
mod endpoints;
mod har;
mod infer;
mod typescript;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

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
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::List { file } => {
            let entries = har::read_entries(&file)?;
            let endpoints = endpoints::collect(&entries);
            io::stdout().write_all(endpoints::render_table(&endpoints).as_bytes())?;
        }
        Command::Generate { file, output } => generate(&file, &output)?,
    }

    Ok(())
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
