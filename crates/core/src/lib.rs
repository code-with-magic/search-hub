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

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SourceTestStatus {
    pub ok: bool,
    pub tested_at_ms: u64,
    pub duration_ms: u64,
    pub count: usize,
    pub examples: Vec<String>,
    pub error: Option<String>,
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

pub fn model_key_env_allowed(name: &str) -> bool {
    (name == "OPENAI_API_KEY"
        || name
            .strip_prefix("SEARCH_HUB_MODEL_")
            .is_some_and(|suffix| !suffix.is_empty()))
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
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

#[cfg(test)]
mod model_key_tests {
    use super::model_key_env_allowed;

    #[test]
    fn only_dedicated_model_key_names_are_allowed() {
        assert!(model_key_env_allowed("OPENAI_API_KEY"));
        assert!(model_key_env_allowed("SEARCH_HUB_MODEL_LOCAL_API_KEY"));
        for name in [
            "EXA_API_KEY",
            "TAVILY_API_KEY",
            "BRAVE_API_KEY",
            "KEENABLE_API_KEY",
            "SEARCH_HUB_MODEL_",
            "SEARCH_HUB_MODEL_bad",
        ] {
            assert!(!model_key_env_allowed(name), "{name}");
        }
    }
}
