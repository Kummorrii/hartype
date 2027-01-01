//! Reads the command line and hands the work to the other modules.

mod endpoints;
mod har;

use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::Result;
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
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::List { file } => {
            let entries = har::read_entries(&file)?;
            let endpoints = endpoints::collect(&entries);
            io::stdout().write_all(endpoints::render_table(&endpoints).as_bytes())?;
        }
    }

    Ok(())
}
