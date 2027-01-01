//! Reads a HAR file into Rust structs.
//!
//! The structs name only the fields we need. Headers, cookies and bodies are
//! never stored, so later code can't print them by accident.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;
use serde_json::error::Category;

#[derive(Deserialize)]
struct Har {
    log: Log,
}

#[derive(Deserialize)]
struct Log {
    entries: Vec<Entry>,
}

/// One recorded request and its response.
#[derive(Deserialize)]
pub struct Entry {
    pub request: Request,
    pub response: Response,
}

#[derive(Deserialize)]
pub struct Request {
    pub method: String,
    pub url: String,
}

#[derive(Deserialize)]
pub struct Response {
    pub status: i64,
    #[serde(default)]
    pub content: Content,
}

#[derive(Default, Deserialize)]
pub struct Content {
    #[serde(default, rename = "mimeType")]
    pub mime_type: String,
}

/// Opens a HAR file and returns its recorded requests.
pub fn read_entries(file: &Path) -> Result<Vec<Entry>> {
    let text =
        fs::read_to_string(file).with_context(|| format!("could not read {}", file.display()))?;
    // Some Windows tools put an invisible byte order mark at the start.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);

    let har: Har = serde_json::from_str(text).map_err(|error| describe(file, &error))?;
    Ok(har.log.entries)
}

/// Builds our own message, because serde_json's can quote values from the file.
fn describe(file: &Path, error: &serde_json::Error) -> anyhow::Error {
    let problem = match error.classify() {
        Category::Data => "is not a HAR recording (a field is missing or has the wrong type)",
        Category::Syntax | Category::Eof | Category::Io => "is not valid JSON",
    };
    anyhow!(
        "{} {problem}, at line {}, column {}",
        file.display(),
        error.line(),
        error.column()
    )
}
