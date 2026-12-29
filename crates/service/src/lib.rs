mod ai;

use futures::future::join_all;
use search_hub_core::{
    ModelConfig, SearchParams, SearchResponse, Source, SourceInput, WorkflowLayout,
    filter::{self, FilterConfig},
    rank,
    trace::{RunTrace, TraceEvent},
};
use search_hub_storage::Store;
use std::{
    collections::HashSet,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
pub struct SearchHub {
    store: Store,
    client: reqwest::Client,
    provider_client: reqwest::Client,
}

impl SearchHub {
    pub fn new(store: Store) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 10
                    || !search_hub_storage::valid_endpoint(attempt.url().as_str())
                {
                    attempt.error("source redirect rejected")
                } else {
                    attempt.follow()
                }
            }))
            .user_agent("SearchHub/0.1 (multi-source search)")
            .build()
            .map_err(|e| e.to_string())?;
        let provider_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("SearchHub/0.1 (multi-source search)")
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            store,
            client,
            provider_client,
        })
    }

    pub fn recent_runs(
        &self,
        limit: usize,
    ) -> Result<Vec<search_hub_core::trace::RunSummary>, String> {
        self.store.recent_runs(limit.clamp(1, 30))
    }
    pub fn run(&self, id: &str) -> Result<Option<SearchResponse>, String> {
        self.store.run(id)
    }
    pub fn sources(&self) -> Result<Vec<Source>, String> {
        self.store.sources()
    }
    pub fn filter_config(&self) -> Result<FilterConfig, String> {
        self.store.filter_config()
    }
    pub fn save_filter_config(&self, config: &FilterConfig) -> Result<(), String> {
        self.store.save_filter_config(config)
    }
    pub fn model(&self) -> Result<ModelConfig, String> {
        self.store.model()
    }
    pub fn model_ready(&self) -> Result<bool, String> {
        let config = self.model()?;
        Ok(search_hub_core::model_key_env_allowed(&config.api_key_env)
            && std::env::var(&config.api_key_env).is_ok_and(|key| !key.is_empty()))
    }
    pub fn add_source(&self, input: &SourceInput) -> Result<String, String> {
        self.store.add_source(input)
    }
    pub fn allowed_commands(&self) -> Vec<String> {
        search_hub_storage::allowed_commands()
    }
    pub fn update_source(&self, id: &str, input: &SourceInput) -> Result<bool, String> {
        self.store.update_source(id, input)
    }
    pub fn workflow_layout(&self) -> Result<WorkflowLayout, String> {
        self.store.workflow_layout()
    }
    pub fn save_workflow_layout(&self, layout: &WorkflowLayout) -> Result<(), String> {
        self.store.save_workflow_layout(layout)
    }
    pub fn delete_source(&self, id: &str) -> Result<bool, String> {
        self.store.delete_source(id)
    }
    pub fn toggle_source(&self, id: &str, enabled: bool) -> Result<bool, String> {
        self.store.toggle_source(id, enabled)
    }
    pub fn save_model(&self, config: &ModelConfig) -> Result<(), String> {
        self.store.save_model(config)
    }

    pub async fn search(&self, params: SearchParams) -> Result<SearchResponse, String> {
        let started = Instant::now();
        let started_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_millis() as u64;
        let query = params.q.trim();
        if query.is_empty() || query.chars().count() > 200 {
            return Err("query must contain 1–200 characters".into());
        }
        let selected: Option<HashSet<String>> = params
            .sources
            .map(|value| value.split(',').map(|s| s.trim().to_string()).collect());
        let sources: Vec<_> = self
            .sources()?
            .into_iter()
            .filter(|source| {
                source.enabled && selected.as_ref().is_none_or(|ids| ids.contains(&source.id))
            })
            .collect();
        let responses = join_all(sources.iter().map(|source| async {
            let fetch_started = Instant::now();
            let offset = started.elapsed().as_millis() as u64;
            let response = match source.kind.as_str() {
                "cli" | "mcp" => search_hub_connectors::fetch(source, query).await,
                "http" => {
                    let client =
                        if matches!(source.id.as_str(), "keenable" | "exa" | "tavily" | "brave") {
                            &self.provider_client
                        } else {
                            &self.client
                        };
                    search_hub_sources::fetch(client, source, query).await
                }
                _ => Err("unknown source type".into()),
            };
            (response, offset, fetch_started.elapsed().as_millis() as u64)
        }))
        .await;
        let mut events = Vec::new();
        let mut warnings = Vec::new();
        let mut hits = Vec::new();
        for (source, (response, offset, elapsed)) in sources.iter().zip(responses) {
            let input = hits.len();
            let (status, message) = match response {
                Ok(mut items) => {
                    items.truncate(source.max_results);
                    hits.extend(items);
                    ("ok", None)
                }
                Err(error) => {
                    warnings.push(format!("{}: {error}", source.name));
                    ("error", Some(error))
                }
            };
            events.push(TraceEvent {
                step: "source".into(),
                source_id: Some(source.id.clone()),
                status: status.into(),
                started_ms: offset,
                duration_ms: elapsed,
                input: 0,
                output: hits.len() - input,
                message,
            });
        }
        let config = self.filter_config()?;
        let rank_started = Instant::now();
        let offset = started.elapsed().as_millis() as u64;
        let fetched = hits.len();
        let ranked = rank(hits, query);
        events.push(TraceEvent {
            step: "rank".into(),
            source_id: None,
            status: "ok".into(),
            started_ms: offset,
            duration_ms: rank_started.elapsed().as_millis() as u64,
            input: fetched,
            output: ranked.len(),
            message: None,
        });
        let filter_started = Instant::now();
        let offset = started.elapsed().as_millis() as u64;
        let (mut hits, mut stats) = filter::apply(ranked.clone(), &config);
        events.push(TraceEvent {
            step: "local_filter".into(),
            source_id: None,
            status: "ok".into(),
            started_ms: offset,
            duration_ms: filter_started.elapsed().as_millis() as u64,
            input: ranked.len(),
            output: hits.len(),
            message: Some(format!(
                "排除 {} · URL 去重 {} · 标题去重 {}",
                stats.excluded, stats.url_duplicates, stats.title_duplicates
            )),
        });
        let mut mode = "local".to_string();
        let mut agent = None;
        if params.mode.as_deref() == Some("ai") && !hits.is_empty() {
            let mut agent_config = config;
            agent_config.dedupe_titles = false;
            let (candidates, agent_stats) = filter::apply(ranked, &agent_config);
            let candidates_len = candidates.len().min(60);
            let agent_started = Instant::now();
            let offset = started.elapsed().as_millis() as u64;
            match ai::filter(&self.client, &self.store, query, candidates).await {
                Ok(decision) => {
                    events.push(TraceEvent {
                        step: "agent_plan".into(),
                        source_id: None,
                        status: "ok".into(),
                        started_ms: offset,
                        duration_ms: decision.plan_ms,
                        input: candidates_len,
                        output: decision.trace.criteria.len(),
                        message: None,
                    });
                    events.push(TraceEvent {
                        step: "agent_decision".into(),
                        source_id: None,
                        status: "ok".into(),
                        started_ms: offset + decision.plan_ms,
                        duration_ms: decision.decision_ms,
                        input: candidates_len,
                        output: candidates_len - decision.removed,
                        message: Some(decision.trace.reason.clone()),
                    });
                    hits = decision.hits;
                    stats = agent_stats;
                    stats.agent_removed = decision.removed;
                    agent = Some(decision.trace);
                    mode = "ai".into();
                }
                Err(error) => {
                    events.push(TraceEvent {
                        step: "agent".into(),
                        source_id: None,
                        status: "fallback".into(),
                        started_ms: offset,
                        duration_ms: agent_started.elapsed().as_millis() as u64,
                        input: candidates_len,
                        output: hits.len(),
                        message: Some(error.clone()),
                    });
                    warnings.push(format!(
                        "AI filtering unavailable; using local filtering: {error}"
                    ));
                }
            }
        }
        let output_started = Instant::now();
        let offset = started.elapsed().as_millis() as u64;
        let input = hits.len();
        hits.truncate(params.limit.unwrap_or(20).clamp(1, 50));
        stats.kept = hits.len();
        events.push(TraceEvent {
            step: "output".into(),
            source_id: None,
            status: "ok".into(),
            started_ms: offset,
            duration_ms: output_started.elapsed().as_millis() as u64,
            input,
            output: hits.len(),
            message: None,
        });
        let trace = RunTrace {
            id: format!(
                "run-{}-{}",
                started_at_ms,
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|e| e.to_string())?
                    .as_nanos()
            ),
            started_at_ms,
            total_ms: started.elapsed().as_millis() as u64,
            events,
        };
        let mut response = SearchResponse {
            query: query.into(),
            results: hits,
            warnings,
            mode,
            stats,
            agent,
            trace,
        };
        if let Err(error) = self.store.save_run(&response) {
            response.warnings.push(format!("运行记录保存失败: {error}"));
        }
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn rejects_redirects_to_unapproved_http_hosts() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/search", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 1024];
            assert!(socket.read(&mut buffer).await.unwrap() > 0);
            socket.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://example.org/search\r\nContent-Length: 0\r\n\r\n").await.unwrap();
        });
        let hub = SearchHub::new(Store::open(std::path::Path::new(":memory:")).unwrap()).unwrap();
        let error = hub
            .client
            .get(endpoint)
            .send()
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("redirect"));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn accepts_two_hundred_chinese_characters() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let hub = SearchHub::new(store.clone()).unwrap();
        for source in store.sources().unwrap() {
            store.toggle_source(&source.id, false).unwrap();
        }
        let response = hub
            .search(SearchParams {
                q: "中".repeat(200),
                sources: None,
                limit: None,
                mode: None,
            })
            .await
            .unwrap();
        assert!(response.results.is_empty());
    }

    #[tokio::test]
    async fn records_source_latency_and_persists_run() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/search", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = [0u8; 2048];
            let bytes_read = socket.read(&mut buffer).await.unwrap();
            assert!(bytes_read > 0);
            tokio::time::sleep(Duration::from_millis(55)).await;
            let body = r#"{"results":[{"title":"Rust guide","url":"https://example.org/one"},{"title":"Rust book","url":"https://example.org/two"}]}"#;
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
        });
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        for id in ["wikipedia", "hackernews", "openlibrary"] {
            store.toggle_source(id, false).unwrap();
        }
        let id = store
            .add_source(&SourceInput {
                name: "Local fixture".into(),
                kind: "http".into(),
                endpoint,
                command: String::new(),
                args: vec![],
                tool: String::new(),
                description: String::new(),
                max_results: 1,
            })
            .unwrap();
        let hub = SearchHub::new(store).unwrap();
        let result = hub
            .search(SearchParams {
                q: "rust".into(),
                sources: None,
                limit: None,
                mode: None,
            })
            .await
            .unwrap();
        assert_eq!(result.results.len(), 1);
        assert_eq!(
            result.trace.events[0].source_id.as_deref(),
            Some(id.as_str())
        );
        assert!(result.trace.events[0].duration_ms >= 50);
        assert_eq!(result.trace.events[0].output, 1);
        assert!(
            result
                .trace
                .events
                .iter()
                .any(|event| event.step == "local_filter")
        );
        assert_eq!(hub.recent_runs(10).unwrap().len(), 1);
        let replay = hub.run(&result.trace.id).unwrap().unwrap();
        assert_eq!(replay.trace.total_ms, result.trace.total_ms);
        server.await.unwrap();
    }
}
