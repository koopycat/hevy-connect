//! Capture the public OpenAPI JSON verbatim without sending credentials.
//! ```text
//! cargo run --example api-sync            write the capture if it changed
//! cargo run --example api-sync -- --check report drift; exit 1 if changed, write nothing
//! ```
//!
//! This is deliberately not part of `just check`: it needs the network, and a
//! change in Hevy's contract should be reviewed, not absorbed.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use serde_json::Value;

const SOURCE_URL: &str = "https://developers.hevy.com/openapi.json";
const MAX_SPEC_BYTES: u64 = 4 * 1024 * 1024;

fn capture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs/hevy-openapi.json")
}

fn validate(text: &str) -> Result<(), String> {
    let spec: Value =
        serde_json::from_str(text).map_err(|error| format!("Invalid JSON: {error}"))?;
    if !spec["openapi"].is_string()
        || !spec["paths"]
            .as_object()
            .is_some_and(|paths| paths.contains_key("/v1/workouts"))
    {
        return Err("Expected a Hevy OpenAPI document.".into());
    }
    Ok(())
}

fn fetch_live_spec() -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .max_redirects_will_error(true)
        .build()
        .into();
    let mut response = agent
        .get(SOURCE_URL)
        .call()
        .map_err(|error| format!("Fetching {SOURCE_URL} failed: {error}."))?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_SPEC_BYTES)
        .read_to_string()
        .map_err(|error| format!("Reading {SOURCE_URL} failed: {error}."))
}

fn run(check_only: bool) -> Result<bool, String> {
    let live = fetch_live_spec()?;
    validate(&live)?;
    let path = capture_path();
    let committed = std::fs::read_to_string(&path)
        .map_err(|error| format!("Reading {}: {error}.", path.display()))?;

    if live == committed {
        println!("docs/hevy-openapi.json matches the live docs.");
        return Ok(true);
    }
    println!("The live contract differs from the committed capture.");
    if check_only {
        println!(
            "Run `just api-sync` to adopt the change, review it with `git diff docs`, then run `just check`."
        );
        return Ok(false);
    }
    std::fs::write(&path, live).map_err(|error| format!("Writing {}: {error}.", path.display()))?;
    println!("Wrote docs/hevy-openapi.json.");
    println!(
        "Next: review `git diff docs`, update the capture date in docs/hevy-api-analysis.md and AGENTS.md, then run `just check`."
    );
    Ok(true)
}

fn main() -> ExitCode {
    let check_only = std::env::args().any(|arg| arg == "--check");
    match run(check_only) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            println!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[path = "api_sync/tests.rs"]
mod tests;
