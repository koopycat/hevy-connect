//! Bounded file and stdin reads for mutations, credentials and offline exports.

use std::io;
use std::path::Path;

use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::fsutil::{is_symlink_error, open_no_follow, read_capped};

pub const MAX_INPUT_BYTES: usize = 1024 * 1024;

fn too_large(limit: usize) -> Error {
    Error::validation(format!("Input must not exceed {limit} bytes."))
}

pub fn read_stdin() -> Result<String> {
    utf8(stdin_bytes(MAX_INPUT_BYTES)?)
}
fn stdin_bytes(limit: usize) -> Result<Vec<u8>> {
    let (bytes, more) = read_capped(io::stdin().lock(), limit)
        .map_err(|_| Error::validation("Standard input could not be read."))?;
    if more {
        return Err(too_large(limit));
    }
    Ok(bytes)
}

/// Mutation input is sent to Hevy, so invalid bytes must fail instead of
/// being silently replaced.
fn utf8(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes)
        .map_err(|_| Error::validation("The mutation input must be valid UTF-8."))
}

fn read_file(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let not_regular =
        || Error::validation("The mutation input must be a regular, non-symbolic-link file.");
    let file = open_no_follow(path).map_err(|error| match error {
        _ if is_symlink_error(&error) => not_regular(),
        _ if error.kind() == io::ErrorKind::NotFound => {
            Error::validation("The mutation input file could not be inspected.")
        }
        _ => Error::validation("The mutation input file could not be opened safely."),
    })?;
    let metadata = file
        .metadata()
        .map_err(|_| Error::validation("The mutation input file could not be inspected."))?;
    if !metadata.is_file() {
        return Err(not_regular());
    }
    if metadata.len() > limit as u64 {
        return Err(Error::validation(format!(
            "The mutation input must not exceed {limit} bytes."
        )));
    }
    let (bytes, more) = read_capped(file, limit)
        .map_err(|_| Error::validation("The mutation input file could not be read."))?;
    if more {
        return Err(too_large(limit));
    }
    Ok(bytes)
}

/// Offline analysis accepts a complete paginated export, often larger than a write.
pub fn read_export(source: &str, cwd: &Path) -> Result<Value> {
    const LIMIT: usize = 64 * 1024 * 1024;
    let bytes = if source == "-" {
        stdin_bytes(LIMIT)?
    } else {
        read_file(&cwd.join(source), LIMIT)?
    };
    serde_json::from_slice(&bytes)
        .map_err(|_| Error::validation("Expected a complete JSON export. Use --full --json."))
}

/// Only sniff the format locally. Hevy decodes the image and checks pixel limits.
pub fn read_image(source: &str, cwd: &Path) -> Result<(Vec<u8>, &'static str)> {
    const LIMIT: usize = 10 * 1024 * 1024;
    let bytes = if source == "-" {
        stdin_bytes(LIMIT)?
    } else {
        read_file(&cwd.join(source), LIMIT)?
    };
    let mime = if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        return Err(Error::validation("Expected a JPEG, PNG or WebP image."));
    };
    Ok((bytes, mime))
}

/// The JSON object in `source`: a path (relative to `cwd`) or `-` for stdin.
pub fn read_json_object(source: &str, cwd: &Path) -> Result<Map<String, Value>> {
    let text = if source == "-" {
        read_stdin()?
    } else {
        utf8(read_file(&cwd.join(source), MAX_INPUT_BYTES)?)?
    };
    match serde_json::from_str(&text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(Error::validation(
            "The mutation input must be a JSON object.",
        )),
        Err(_) => Err(Error::validation(
            "The mutation input must contain valid JSON.",
        )),
    }
}

#[cfg(test)]
mod tests;
