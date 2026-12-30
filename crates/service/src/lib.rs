mod ai;

use futures::{StreamExt, stream::FuturesUnordered};
use search_hub_core::{
    Hit, ModelConfig, SearchParams, SearchResponse, Source, SourceInput, SourceTestStatus,
    WorkflowLayout,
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

    pub fn source_tests(
        &self,
    ) -> Result<std::collections::HashMap<String, SourceTestStatus>, String> {
        self.store.source_tests()
    }

    pub async fn test_source(&self, id: &str, query: &str) -> Result<SourceTestStatus, String> {
        let source = self
            .sources()?
            .into_iter()
            .find(|source| source.id == id)
            .ok_or("unknown source")?;
        let status = self.run_source_test(&source, query).await?;
        self.store.save_source_test(id, &status)?;
        Ok(status)
    }

    pub async fn test_draft(
        &self,
        input: &SourceInput,
        query: &str,
    ) -> Result<SourceTestStatus, String> {
        search_hub_storage::validate_source_input(input)?;
        let source = Source {
            id: "custom-preview".into(),
            name: input.name.clone(),
            description: input.description.clone(),
            enabled: false,
            endpoint: input.endpoint.clone(),
            kind: input.kind.clone(),
            command: input.command.clone(),
            args: input.args.clone(),
            tool: input.tool.clone(),
            max_results: input.max_results,
        };
        self.run_source_test(&source, query).await
    }

    async fn run_source_test(
        &self,
        source: &Source,
        query: &str,
    ) -> Result<SourceTestStatus, String> {
        let query = query.trim();
        if query.is_empty() || query.chars().count() > 200 {
            return Err("test query must contain 1–200 characters".into());
        }
        let started = Instant::now();
        let result = match source.kind.as_str() {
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
        let (ok, count, examples, error) = match result {
            Ok(mut hits) => {
                hits.truncate(source.max_results);
                let examples = hits
                    .iter()
                    .take(3)
                    .map(|hit| hit.title.chars().take(120).collect())
                    .collect();
                (true, hits.len(), examples, None)
            }
            Err(error) => (false, 0, Vec::new(), Some(error)),
        };
        let tested_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_millis() as u64;
        Ok(SourceTestStatus {
            ok,
            tested_at_ms,
            duration_ms: started.elapsed().as_millis() as u64,
            count,
            examples,
            error,
        })
    }

    pub async fn search(&self, params: SearchParams) -> Result<SearchResponse, String> {
        self.search_with_progress(params, |_, _, _, _, _| {}).await
    }

    pub async fn search_with_progress<F>(
        &self,
        params: SearchParams,
        mut progress: F,
    ) -> Result<SearchResponse, String>
    where
        F: FnMut(usize, usize, &str, Vec<Hit>, &[String]),
    {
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
        let config = self.filter_config()?;
        let pending = sources
            .iter()
            .map(|source| async move {
                let fetch_started = Instant::now();
                let offset = started.elapsed().as_millis() as u64;
                let response = match source.kind.as_str() {
                    "cli" | "mcp" => search_hub_connectors::fetch(source, query).await,
                    "http" => {
                        let client = if matches!(
                            source.id.as_str(),
                            "keenable" | "exa" | "tavily" | "brave"
                        ) {
                            &self.provider_client
                        } else {
                            &self.client
                        };
                        search_hub_sources::fetch(client, source, query).await
                    }
                    _ => Err("unknown source type".into()),
                };
                (
                    source,
                    response,
                    offset,
                    fetch_started.elapsed().as_millis() as u64,
                )
            })
            .collect::<FuturesUnordered<_>>();
        let mut pending = pending;
        let mut events = Vec::new();
        let mut warnings = Vec::new();
        let mut hits = Vec::new();
        let total = sources.len();
        while let Some((source, response, offset, elapsed)) = pending.next().await {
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
            let mut preview_hits = hits.clone();
            preview_hits.sort_by(|a, b| a.source.cmp(&b.source));
            let (mut preview, _) = filter::apply(rank(preview_hits, query), &config);
            preview.truncate(params.limit.unwrap_or(20).clamp(1, 50));
            progress(events.len(), total, &source.id, preview, &warnings);
        }
        let rank_started = Instant::now();
        let offset = started.elapsed().as_millis() as u64;
        let fetched = hits.len();
        hits.sort_by(|a, b| a.source.cmp(&b.source));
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
    async fn emits_fast_source_before_slow_source_and_finishes_with_full_trace() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/search", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut tasks = Vec::new();
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                tasks.push(tokio::spawn(async move {
                    let mut buffer = [0u8; 2048];
                    let size = socket.read(&mut buffer).await.unwrap();
                    let slow = String::from_utf8_lossy(&buffer[..size]).contains("slow=1");
                    if slow {
                        tokio::time::sleep(Duration::from_millis(150)).await;
                    }
                    let title = "Shared guide";
                    let body = format!(r#"{{"results":[{{"title":"{title}","url":"https://example.org/shared"}}]}}"#);
                    socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
                }));
            }
            for task in tasks {
                task.await.unwrap();
            }
        });
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        for source in store.sources().unwrap() {
            store.toggle_source(&source.id, false).unwrap();
        }
        let add = |name: &str, endpoint: String| {
            store
                .add_source(&SourceInput {
                    name: name.into(),
                    kind: "http".into(),
                    endpoint,
                    command: String::new(),
                    args: vec![],
                    tool: String::new(),
                    description: String::new(),
                    max_results: 10,
                })
                .unwrap()
        };
        let slow = add("Slow", format!("{endpoint}?slow=1"));
        let fast = add("Fast", endpoint);
        store.toggle_source(&slow, true).unwrap();
        store.toggle_source(&fast, true).unwrap();
        let hub = SearchHub::new(store).unwrap();
        let mut progress = Vec::new();
        let result = hub
            .search_with_progress(
                SearchParams {
                    q: "guide".into(),
                    sources: None,
                    limit: None,
                    mode: None,
                },
                |completed, total, source_id, hits, _| {
                    progress.push((completed, total, source_id.to_string(), hits));
                },
            )
            .await
            .unwrap();
        assert_eq!(progress.len(), 2);
        assert_eq!((progress[0].0, progress[0].1), (1, 2));
        assert_eq!(progress[0].2, fast);
        assert_eq!(progress[0].3.len(), 1);
        assert_eq!(progress[1].2, slow);
        assert_eq!(result.results.len(), 1);
        assert_eq!(result.results[0].source, slow.min(fast));
        assert_eq!(
            result
                .trace
                .events
                .iter()
                .filter(|e| e.step == "source")
                .count(),
            2
        );
        assert_eq!(hub.recent_runs(10).unwrap().len(), 1);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn tests_disabled_draft_and_saved_source_without_enabling_it() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/search", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buffer = [0u8; 2048];
                assert!(socket.read(&mut buffer).await.unwrap() > 0);
                let body = r#"{"results":[{"title":"Test hit","url":"https://example.org/one"}]}"#;
                socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
            }
        });
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let hub = SearchHub::new(store.clone()).unwrap();
        let input = SourceInput {
            name: "Local test".into(),
            kind: "http".into(),
            endpoint,
            command: String::new(),
            args: vec![],
            tool: String::new(),
            description: String::new(),
            max_results: 5,
        };
        let draft = hub.test_draft(&input, "guide").await.unwrap();
        assert!(draft.ok);
        assert_eq!(draft.examples, vec!["Test hit"]);
        assert!(hub.source_tests().unwrap().is_empty());
        let id = hub.add_source(&input).unwrap();
        assert!(
            !hub.sources()
                .unwrap()
                .iter()
                .find(|s| s.id == id)
                .unwrap()
                .enabled
        );
        let saved = hub.test_source(&id, "guide").await.unwrap();
        assert_eq!(saved.count, 1);
        assert_eq!(hub.source_tests().unwrap()[&id].count, 1);
        assert!(
            !hub.sources()
                .unwrap()
                .iter()
                .find(|s| s.id == id)
                .unwrap()
                .enabled
        );
        assert!(hub.update_source(&id, &input).unwrap());
        assert!(!hub.source_tests().unwrap().contains_key(&id));
        server.await.unwrap();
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
        store.toggle_source(&id, true).unwrap();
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
