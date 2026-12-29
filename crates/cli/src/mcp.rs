use search_hub_core::SearchParams;
use search_hub_service::SearchHub;
use serde_json::{Value, json};
use std::io;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub async fn run(hub: SearchHub) -> io::Result<()> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        let message: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let Some(id) = message.get("id") else {
            continue;
        };
        let result = match message.get("method").and_then(Value::as_str).unwrap_or("") {
            "initialize" => {
                json!({"protocolVersion": "2025-03-26", "capabilities": {"tools": {}}, "serverInfo": {"name": "search-hub", "version": env!("CARGO_PKG_VERSION")}})
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools": [
                {"name": "search", "description": "Search enabled sources and return ranked, deduplicated results", "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}, "sources": {"type": "array", "items": {"type": "string"}}, "limit": {"type": "integer", "minimum": 1, "maximum": 50}, "mode": {"type": "string", "enum": ["local", "ai"]}}, "required": ["query"]}},
                {"name": "list_sources", "description": "List search sources and their enabled status", "inputSchema": {"type": "object", "properties": {}}}
            ]}),
            "tools/call" => {
                let args = &message["params"]["arguments"];
                match message["params"]["name"].as_str().unwrap_or("") {
                    "search" => match hub
                        .search(SearchParams {
                            q: args["query"].as_str().unwrap_or("").into(),
                            sources: args["sources"].as_array().map(|v| {
                                v.iter()
                                    .filter_map(Value::as_str)
                                    .collect::<Vec<_>>()
                                    .join(",")
                            }),
                            limit: args["limit"].as_u64().map(|n| n as usize),
                            mode: args["mode"].as_str().map(str::to_string),
                        })
                        .await
                    {
                        Ok(v) => {
                            json!({"content": [{"type": "text", "text": serde_json::to_string(&v).unwrap()}]})
                        }
                        Err(e) => {
                            json!({"isError": true, "content": [{"type": "text", "text": e}]})
                        }
                    },
                    "list_sources" => {
                        json!({"content": [{"type": "text", "text": serde_json::to_string(&hub.sources().unwrap_or_default()).unwrap()}]})
                    }
                    _ => {
                        json!({"isError": true, "content": [{"type": "text", "text": "unknown tool"}]})
                    }
                }
            }
            _ => {
                let reply = json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Method not found"}});
                stdout.write_all(format!("{reply}\n").as_bytes()).await?;
                stdout.flush().await?;
                continue;
            }
        };
        let reply = json!({"jsonrpc": "2.0", "id": id, "result": result});
        stdout.write_all(format!("{reply}\n").as_bytes()).await?;
        stdout.flush().await?;
    }
    Ok(())
}
