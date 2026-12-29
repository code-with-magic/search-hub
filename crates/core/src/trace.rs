use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TraceEvent {
    pub step: String,
    pub source_id: Option<String>,
    pub status: String,
    pub started_ms: u64,
    pub duration_ms: u64,
    pub input: usize,
    pub output: usize,
    pub message: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RunTrace {
    pub id: String,
    pub started_at_ms: u64,
    pub total_ms: u64,
    pub events: Vec<TraceEvent>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RunSummary {
    pub id: String,
    pub query: String,
    pub mode: String,
    pub started_at_ms: u64,
    pub total_ms: u64,
    pub results: usize,
}
