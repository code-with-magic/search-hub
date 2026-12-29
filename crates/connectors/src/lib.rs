mod cli;
mod mcp;

use search_hub_core::{Hit, Source};
use serde_json::Value;
use std::process::Stdio;
use tokio::process::{Child, Command};

pub async fn fetch(source: &Source, query: &str) -> Result<Vec<Hit>, String> {
    if !search_hub_storage::command_allowed(&source.command) {
        return Err("executable is not allowlisted by SEARCH_HUB_ALLOWED_COMMANDS".into());
    }
    match source.kind.as_str() {
        "cli" => cli::fetch(source, query).await,
        "mcp" => mcp::fetch(source, query).await,
        _ => Err("unknown command source type".into()),
    }
}

fn spawn(source: &Source, query: &str) -> Result<Child, String> {
    if std::env::current_exe()
        .ok()
        .and_then(|path| path.canonicalize().ok())
        == std::path::Path::new(&source.command).canonicalize().ok()
    {
        return Err("Search Hub cannot launch itself as a source (recursive search)".into());
    }
    let mut command = Command::new(&source.command);
    command.args(source.args.iter().map(|arg| arg.replace("{query}", query)));
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command.kill_on_drop(true);
    command.spawn().map_err(|error| error.to_string())
}

fn parse_hits(value: &Value, source: &Source) -> Result<Vec<Hit>, String> {
    let items = value
        .get("results")
        .or_else(|| value.as_array().map(|_| value))
        .and_then(Value::as_array)
        .ok_or("expected a JSON results array")?;
    Ok(items
        .iter()
        .take(50)
        .filter_map(|item| {
            let title = item.get("title")?.as_str()?.trim();
            let url = item.get("url")?.as_str()?;
            let parsed = url::Url::parse(url).ok()?;
            if title.is_empty() || !matches!(parsed.scheme(), "https" | "http") {
                return None;
            }
            Some(Hit {
                title: title.chars().take(300).collect(),
                url: url.into(),
                snippet: item
                    .get("snippet")
                    .or_else(|| item.get("content"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(700)
                    .collect(),
                source: source.id.clone(),
                score: 0.0,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source() -> Source {
        Source {
            id: "custom-test".into(),
            name: "Test".into(),
            description: String::new(),
            enabled: true,
            endpoint: String::new(),
            kind: "cli".into(),
            command: String::new(),
            args: vec![],
            tool: "search".into(),
            max_results: 15,
        }
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn cli_adapter_reads_structured_json() {
        if !std::path::Path::new("/usr/bin/printf").exists() {
            return;
        }
        let mut source = source();
        source.command = "/usr/bin/printf".into();
        source.args = vec![
            r#"{"results":[{"title":"%s","url":"https://example.org/cli"}]}"#.into(),
            "{query}".into(),
        ];
        let hits = cli::fetch(&source, "Rust").await.unwrap();
        assert_eq!(hits[0].title, "Rust");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn mcp_adapter_calls_search_tool() {
        if !std::path::Path::new("/usr/bin/python3").exists() {
            return;
        }
        let mut source = source();
        source.kind = "mcp".into();
        source.command = "/usr/bin/python3".into();
        source.args = vec![format!(
            "{}/tests/fixtures/mock_mcp.py",
            env!("CARGO_MANIFEST_DIR")
        )];
        let hits = mcp::fetch(&source, "Rust").await.unwrap();
        assert_eq!(hits[0].title, "MCP: Rust");
    }

    #[test]
    fn accepts_structured_hits_only() {
        let hits = parse_hits(
            &serde_json::json!({"results":[
                {"title":"Good", "url":"https://example.org/page", "snippet":"content"},
                {"title":"Bad", "url":"javascript:alert(1)"}
            ]}),
            &source(),
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source, "custom-test");
        assert!(parse_hits(&serde_json::json!({"text":"wrong format"}), &source()).is_err());
    }
}
