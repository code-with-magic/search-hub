pub mod filter;
mod rank;
pub mod trace;

pub use rank::{normalize_url, rank};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Serialize, Deserialize, Clone, Copy)]
pub struct NodePosition {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct WorkflowLayout {
    pub positions: HashMap<String, NodePosition>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub endpoint: String,
    pub kind: String,
    pub command: String,
    pub args: Vec<String>,
    pub tool: String,
    pub max_results: usize,
}

#[derive(Debug, Deserialize)]
pub struct SourceInput {
    pub name: String,
    #[serde(default = "http_kind")]
    pub kind: String,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub tool: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_max_results")]
    pub max_results: usize,
}

fn default_max_results() -> usize {
    15
}

fn http_kind() -> String {
    "http".into()
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ModelConfig {
    pub base_url: String,
    pub model: String,
    pub api_key_env: String,
}

impl Default for ModelConfig {
    fn default() -> Self {
        Self {
            base_url: "https://api.openai.com/v1/".into(),
            model: "gpt-4o-mini".into(),
            api_key_env: "OPENAI_API_KEY".into(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Hit {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub source: String,
    pub score: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SearchResponse {
    pub query: String,
    pub results: Vec<Hit>,
    pub warnings: Vec<String>,
    pub mode: String,
    pub stats: filter::FilterStats,
    pub agent: Option<AgentTrace>,
    pub trace: trace::RunTrace,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AgentTrace {
    pub criteria: Vec<String>,
    pub reason: String,
    pub duplicate_groups: Vec<Vec<usize>>,
}

#[derive(Debug, Deserialize)]
pub struct SearchParams {
    pub q: String,
    pub sources: Option<String>,
    pub limit: Option<usize>,
    pub mode: Option<String>,
}
