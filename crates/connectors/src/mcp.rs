use crate::{parse_hits, spawn};
use search_hub_core::{Hit, Source};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::ChildStdout;

pub(super) async fn fetch(source: &Source, query: &str) -> Result<Vec<Hit>, String> {
    let mut child = spawn(source, query)?;
    let mut stdin = child.stdin.take().ok_or("MCP source stdin unavailable")?;
    let mut lines =
        BufReader::new(child.stdout.take().ok_or("MCP source stdout unavailable")?).lines();
    let exchange = async {
        send(&mut stdin, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"search-hub","version":"0.1.0"}
        }})).await?;
        read(&mut lines, 1).await?;
        send(
            &mut stdin,
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        )
        .await?;
        send(
            &mut stdin,
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
                "name":source.tool,"arguments":{"query":query}
            }}),
        )
        .await?;
        let response = read(&mut lines, 2).await?;
        if response.pointer("/result/isError").and_then(Value::as_bool) == Some(true) {
            return Err("MCP search tool reported an error".into());
        }
        let text = response
            .pointer("/result/content")
            .and_then(Value::as_array)
            .and_then(|content| {
                content
                    .iter()
                    .find(|item| item.get("type").and_then(Value::as_str) == Some("text"))
            })
            .and_then(|item| item.get("text").and_then(Value::as_str))
            .ok_or("MCP search tool did not return text JSON")?;
        let value: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
        parse_hits(&value, source)
    };
    let result = tokio::time::timeout(Duration::from_secs(8), exchange)
        .await
        .map_err(|_| "MCP source timed out".to_string())?;
    let _ = child.start_kill();
    let _ = child.wait().await;
    result
}

async fn send(stdin: &mut tokio::process::ChildStdin, message: Value) -> Result<(), String> {
    stdin
        .write_all(format!("{message}\n").as_bytes())
        .await
        .map_err(|error| error.to_string())?;
    stdin.flush().await.map_err(|error| error.to_string())
}

async fn read(lines: &mut Lines<BufReader<ChildStdout>>, id: u64) -> Result<Value, String> {
    for _ in 0..20 {
        let line = lines
            .next_line()
            .await
            .map_err(|error| error.to_string())?
            .ok_or("MCP source closed before responding")?;
        if line.len() > 1_048_576 {
            return Err("MCP source response exceeds 1 MiB".into());
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if message.get("id").and_then(Value::as_u64) != Some(id) {
            continue;
        }
        if let Some(error) = message.get("error") {
            return Err(format!(
                "MCP source error: {}",
                error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
            ));
        }
        return Ok(message);
    }
    Err("MCP source sent too many unrelated messages".into())
}
