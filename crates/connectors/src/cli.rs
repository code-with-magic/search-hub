use crate::{parse_hits, spawn};
use search_hub_core::{Hit, Source};
use serde_json::Value;
use std::time::Duration;

pub(super) async fn fetch(source: &Source, query: &str) -> Result<Vec<Hit>, String> {
    let child = spawn(source, query)?;
    let output = tokio::time::timeout(Duration::from_secs(8), child.wait_with_output())
        .await
        .map_err(|_| "CLI source timed out".to_string())?
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!("CLI source exited with {}", output.status));
    }
    if output.stdout.len() > 1_048_576 {
        return Err("CLI source response exceeds 1 MiB".into());
    }
    let value: Value = serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
    parse_hits(&value, source)
}
