use rusqlite::{Connection, OptionalExtension, params};
use search_hub_core::{
    ModelConfig, SearchResponse, Source, SourceInput, SourceTestStatus, WorkflowLayout,
    filter::FilterConfig, trace::RunSummary,
};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
pub struct Store(Arc<Mutex<Connection>>);

impl Store {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let db = Connection::open(path).map_err(|e| e.to_string())?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS sources (id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT NOT NULL, enabled INTEGER NOT NULL, endpoint TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL DEFAULT 'http', command TEXT NOT NULL DEFAULT '', args TEXT NOT NULL DEFAULT '[]', tool TEXT NOT NULL DEFAULT 'search', max_results INTEGER NOT NULL DEFAULT 15); CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);").map_err(|e| e.to_string())?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS search_runs (id TEXT PRIMARY KEY, started_at_ms INTEGER NOT NULL, query TEXT NOT NULL, mode TEXT NOT NULL, total_ms INTEGER NOT NULL, results INTEGER NOT NULL, response TEXT NOT NULL); CREATE INDEX IF NOT EXISTS search_runs_recent ON search_runs(started_at_ms DESC);") .map_err(|e| e.to_string())?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS source_tests (source_id TEXT PRIMARY KEY, status TEXT NOT NULL);")
            .map_err(|e| e.to_string())?;
        let columns: std::collections::HashSet<String> = db
            .prepare("PRAGMA table_info(sources)")
            .map_err(|e| e.to_string())?
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?;
        for (name, sql) in [
            (
                "endpoint",
                "ALTER TABLE sources ADD COLUMN endpoint TEXT NOT NULL DEFAULT ''",
            ),
            (
                "kind",
                "ALTER TABLE sources ADD COLUMN kind TEXT NOT NULL DEFAULT 'http'",
            ),
            (
                "command",
                "ALTER TABLE sources ADD COLUMN command TEXT NOT NULL DEFAULT ''",
            ),
            (
                "args",
                "ALTER TABLE sources ADD COLUMN args TEXT NOT NULL DEFAULT '[]'",
            ),
            (
                "tool",
                "ALTER TABLE sources ADD COLUMN tool TEXT NOT NULL DEFAULT 'search'",
            ),
            (
                "max_results",
                "ALTER TABLE sources ADD COLUMN max_results INTEGER NOT NULL DEFAULT 15",
            ),
        ] {
            if !columns.contains(name) {
                db.execute(sql, []).map_err(|e| e.to_string())?;
            }
        }
        for (id, name, description) in [
            (
                "wikipedia",
                "Wikipedia",
                "Encyclopedia articles and summaries",
            ),
            ("openlibrary", "Open Library", "Books, authors and editions"),
            (
                "hackernews",
                "Hacker News",
                "Technology stories and discussions",
            ),
        ] {
            db.execute("INSERT OR IGNORE INTO sources (id, name, description, enabled) VALUES (?1, ?2, ?3, 1)", params![id, name, description]).map_err(|e| e.to_string())?;
        }
        for (id, name, description, endpoint) in [
            (
                "keenable",
                "Keenable",
                "Semantic web search; keyless access available",
                "https://api.keenable.ai/v1/search/public",
            ),
            (
                "exa",
                "Exa",
                "Neural web search with highlights",
                "https://api.exa.ai/search",
            ),
            (
                "tavily",
                "Tavily",
                "Web search for research",
                "https://api.tavily.com/search",
            ),
            (
                "brave",
                "Brave Search",
                "Independent web search index",
                "https://api.search.brave.com/res/v1/web/search",
            ),
        ] {
            db.execute("INSERT OR IGNORE INTO sources (id, name, description, enabled, endpoint) VALUES (?1, ?2, ?3, 0, ?4)", params![id, name, description, endpoint]).map_err(|e| e.to_string())?;
        }
        Ok(Self(Arc::new(Mutex::new(db))))
    }

    pub fn sources(&self) -> Result<Vec<Source>, String> {
        let db = self.0.lock().map_err(|e| e.to_string())?;
        let mut stmt = db
            .prepare("SELECT id, name, description, enabled, endpoint, kind, command, args, tool, max_results FROM sources ORDER BY name")
            .map_err(|e| e.to_string())?;
        stmt.query_map([], |row| {
            Ok(Source {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                enabled: row.get(3)?,
                endpoint: row.get(4)?,
                kind: row.get(5)?,
                command: row.get(6)?,
                args: serde_json::from_str(&row.get::<_, String>(7)?).unwrap_or_default(),
                tool: row.get(8)?,
                max_results: row.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
    }

    pub fn source_tests(
        &self,
    ) -> Result<std::collections::HashMap<String, SourceTestStatus>, String> {
        let db = self.0.lock().map_err(|e| e.to_string())?;
        let mut stmt = db
            .prepare("SELECT source_id, status FROM source_tests")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?;
        rows.map(|row| {
            let (id, value) = row.map_err(|e| e.to_string())?;
            Ok((id, serde_json::from_str(&value).map_err(|e| e.to_string())?))
        })
        .collect()
    }

    pub fn save_source_test(&self, id: &str, status: &SourceTestStatus) -> Result<(), String> {
        let value = serde_json::to_string(status).map_err(|e| e.to_string())?;
        let db = self.0.lock().map_err(|e| e.to_string())?;
        db.execute("INSERT INTO source_tests (source_id,status) VALUES (?1,?2) ON CONFLICT(source_id) DO UPDATE SET status=excluded.status", params![id, value])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn save_run(&self, response: &SearchResponse) -> Result<(), String> {
        let db = self.0.lock().map_err(|e| e.to_string())?;
        let data = serde_json::to_string(response).map_err(|e| e.to_string())?;
        db.execute(
            "INSERT INTO search_runs (id, started_at_ms, query, mode, total_ms, results, response) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![response.trace.id, response.trace.started_at_ms, response.query, response.mode,
                response.trace.total_ms, response.results.len(), data],
        ).map_err(|e| e.to_string())?;
        db.execute("DELETE FROM search_runs WHERE id NOT IN (SELECT id FROM search_runs ORDER BY started_at_ms DESC, id DESC LIMIT 30)", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn recent_runs(&self, limit: usize) -> Result<Vec<RunSummary>, String> {
        let db = self.0.lock().map_err(|e| e.to_string())?;
        let mut stmt = db.prepare("SELECT id, query, mode, started_at_ms, total_ms, results FROM search_runs ORDER BY started_at_ms DESC, id DESC LIMIT ?1")
            .map_err(|e| e.to_string())?;
        stmt.query_map([limit.min(30)], |row| {
            Ok(RunSummary {
                id: row.get(0)?,
                query: row.get(1)?,
                mode: row.get(2)?,
                started_at_ms: row.get(3)?,
                total_ms: row.get(4)?,
                results: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
    }

    pub fn run(&self, id: &str) -> Result<Option<SearchResponse>, String> {
        let db = self.0.lock().map_err(|e| e.to_string())?;
        let data: Option<String> = db
            .query_row(
                "SELECT response FROM search_runs WHERE id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        data.map(|json| serde_json::from_str(&json).map_err(|e| e.to_string()))
            .transpose()
    }

    pub fn model(&self) -> Result<ModelConfig, String> {
        let db = self.0.lock().map_err(|e| e.to_string())?;
        let value: Option<String> = db
            .query_row("SELECT value FROM settings WHERE key='model'", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())?;
        value
            .map(|v| serde_json::from_str(&v).map_err(|e| e.to_string()))
            .unwrap_or(Ok(ModelConfig::default()))
    }

    pub fn filter_config(&self) -> Result<FilterConfig, String> {
        let db = self.0.lock().map_err(|e| e.to_string())?;
        let value: Option<String> = db
            .query_row("SELECT value FROM settings WHERE key='filter'", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|e| e.to_string())?;
        value
            .map(|v| serde_json::from_str(&v).map_err(|e| e.to_string()))
            .unwrap_or(Ok(FilterConfig::default()))
    }

    pub fn save_filter_config(&self, config: &FilterConfig) -> Result<(), String> {
        if !config.title_similarity.is_finite()
            || !(0.5..=1.0).contains(&config.title_similarity)
            || config.exclude_terms.len() > 30
            || config.exclude_domains.len() > 30
            || config
                .exclude_terms
                .iter()
                .chain(&config.exclude_domains)
                .any(|value| value.len() > 80)
        {
            return Err(
                "Filter settings exceed limits (similarity 0.5–1.0, up to 30 short rules each)"
                    .into(),
            );
        }
        let value = serde_json::to_string(config).map_err(|e| e.to_string())?;
        self.0.lock().map_err(|e| e.to_string())?.execute(
            "INSERT INTO settings (key,value) VALUES ('filter',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [value]
        ).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn add_source(&self, input: &SourceInput) -> Result<String, String> {
        validate_source_input(input)?;
        let name = input.name.trim();
        let id = format!(
            "custom-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos()
        );
        let description = if input.description.trim().is_empty() {
            source_description(&input.kind)
        } else {
            input.description.trim()
        };
        let args = serde_json::to_string(&input.args).map_err(|e| e.to_string())?;
        let tool = if input.tool.is_empty() {
            "search"
        } else {
            &input.tool
        };
        self.0.lock().map_err(|e| e.to_string())?.execute(
            "INSERT INTO sources (id,name,description,enabled,endpoint,kind,command,args,tool,max_results) VALUES (?1,?2,?3,0,?4,?5,?6,?7,?8,?9)",
            params![id, name, description, input.endpoint, input.kind, input.command, args, tool, input.max_results],
        ).map_err(|e| e.to_string())?;
        Ok(id)
    }

    pub fn update_source(&self, id: &str, input: &SourceInput) -> Result<bool, String> {
        validate_metadata(input)?;
        let db = self.0.lock().map_err(|e| e.to_string())?;
        if id.starts_with("custom-") {
            validate_source_input(input)?;
            let description = if input.description.trim().is_empty() {
                source_description(&input.kind)
            } else {
                input.description.trim()
            };
            let args = serde_json::to_string(&input.args).map_err(|e| e.to_string())?;
            let tool = if input.tool.is_empty() {
                "search"
            } else {
                &input.tool
            };
            let changed = db.execute(
                "UPDATE sources SET name=?1, description=?2, endpoint=?3, kind=?4, command=?5, args=?6, tool=?7, max_results=?8 WHERE id=?9 AND id LIKE 'custom-%'",
                params![input.name.trim(), description, input.endpoint, input.kind, input.command, args, tool, input.max_results, id],
            ).map_err(|e| e.to_string())? > 0;
            if changed {
                db.execute("DELETE FROM source_tests WHERE source_id=?1", [id])
                    .map_err(|e| e.to_string())?;
            }
            Ok(changed)
        } else if [
            "wikipedia",
            "openlibrary",
            "hackernews",
            "keenable",
            "exa",
            "tavily",
            "brave",
        ]
        .contains(&id)
        {
            // The built-in adapter is fixed; only its display settings and result cap can change.
            let changed = db
                .execute(
                    "UPDATE sources SET name=?1, description=?2, max_results=?3 WHERE id=?4",
                    params![
                        input.name.trim(),
                        input.description.trim(),
                        input.max_results,
                        id
                    ],
                )
                .map_err(|e| e.to_string())?
                > 0;
            if changed {
                db.execute("DELETE FROM source_tests WHERE source_id=?1", [id])
                    .map_err(|e| e.to_string())?;
            }
            Ok(changed)
        } else {
            Ok(false)
        }
    }

    pub fn workflow_layout(&self) -> Result<WorkflowLayout, String> {
        let db = self.0.lock().map_err(|e| e.to_string())?;
        let value: Option<String> = db
            .query_row(
                "SELECT value FROM settings WHERE key='workflow_layout'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        value
            .map(|data| serde_json::from_str(&data).map_err(|e| e.to_string()))
            .unwrap_or(Ok(WorkflowLayout::default()))
    }

    pub fn save_workflow_layout(&self, layout: &WorkflowLayout) -> Result<(), String> {
        if layout.positions.len() > 100
            || layout.positions.iter().any(|(id, position)| {
                id.len() > 100
                    || !position.x.is_finite()
                    || !position.y.is_finite()
                    || position.x.abs() > 10_000.0
                    || position.y.abs() > 10_000.0
            })
        {
            return Err("Workflow layout exceeds size or coordinate limits".into());
        }
        let data = serde_json::to_string(layout).map_err(|e| e.to_string())?;
        self.0.lock().map_err(|e| e.to_string())?.execute(
            "INSERT INTO settings (key,value) VALUES ('workflow_layout',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [data]
        ).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_source(&self, id: &str) -> Result<bool, String> {
        let db = self.0.lock().map_err(|e| e.to_string())?;
        let changed = db
            .execute(
                "DELETE FROM sources WHERE id=?1 AND id LIKE 'custom-%'",
                [id],
            )
            .map_err(|e| e.to_string())?
            > 0;
        if changed {
            db.execute("DELETE FROM source_tests WHERE source_id=?1", [id])
                .map_err(|e| e.to_string())?;
        }
        Ok(changed)
    }

    pub fn toggle_source(&self, id: &str, enabled: bool) -> Result<bool, String> {
        self.0
            .lock()
            .map_err(|e| e.to_string())?
            .execute(
                "UPDATE sources SET enabled=?1 WHERE id=?2",
                params![enabled, id],
            )
            .map(|changed| changed > 0)
            .map_err(|e| e.to_string())
    }

    pub fn save_model(&self, config: &ModelConfig) -> Result<(), String> {
        let valid_url = url::Url::parse(&config.base_url).ok().is_some_and(|url| {
            config.base_url.ends_with('/')
                && url.username().is_empty()
                && url.password().is_none()
                && (url.scheme() == "https"
                    || url.scheme() == "http"
                        && matches!(url.host_str(), Some("localhost" | "127.0.0.1")))
        });
        if !valid_url
            || config.model.trim().is_empty()
            || !search_hub_core::model_key_env_allowed(&config.api_key_env)
        {
            return Err("Use an HTTPS (or localhost) base URL ending in /, a model name, and OPENAI_API_KEY or a SEARCH_HUB_MODEL_* variable".into());
        }
        let value = serde_json::to_string(config).map_err(|e| e.to_string())?;
        self.0.lock().map_err(|e| e.to_string())?.execute(
            "INSERT INTO settings (key,value) VALUES ('model',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [value]
        ).map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn source_description(kind: &str) -> &'static str {
    match kind {
        "cli" => "Local CLI search source",
        "mcp" => "MCP stdio search source",
        _ => "Custom JSON search source",
    }
}

fn validate_metadata(input: &SourceInput) -> Result<(), String> {
    if input.name.trim().is_empty() || input.name.chars().count() > 60 {
        return Err("Source name must contain 1–60 characters".into());
    }
    if input.description.chars().count() > 200 || !(1..=50).contains(&input.max_results) {
        return Err(
            "Description must be under 200 characters and result limit must be 1–50".into(),
        );
    }
    Ok(())
}

pub fn validate_source_input(input: &SourceInput) -> Result<(), String> {
    validate_metadata(input)?;
    match input.kind.as_str() {
        "http" if input.endpoint.len() <= 500 && valid_endpoint(&input.endpoint) => (),
        "http" => {
            return Err("请使用 HTTPS 地址。只有 localhost 或 127.0.0.1 可使用 HTTP。".into());
        }
        "cli" | "mcp" => {
            if !command_allowed(&input.command) {
                return Err("Executable is not allowlisted by SEARCH_HUB_ALLOWED_COMMANDS".into());
            }
            if input.args.len() > 20
                || input
                    .args
                    .iter()
                    .any(|arg| arg.len() > 256 || arg.chars().any(char::is_control))
            {
                return Err(
                    "Use at most 20 short argument tokens without control characters".into(),
                );
            }
            if input.kind == "cli" && !input.args.iter().any(|arg| arg.contains("{query}")) {
                return Err("CLI arguments must include {query}".into());
            }
            if input.kind == "mcp" && !valid_tool_name(&input.tool) {
                return Err(
                    "MCP tool name must be 1–64 letters, digits, underscores or hyphens".into(),
                );
            }
        }
        _ => {
            return Err(
                "Use an HTTPS (or localhost) HTTP endpoint, or an allowlisted CLI/MCP executable"
                    .into(),
            );
        }
    }
    Ok(())
}

pub fn allowed_commands() -> Vec<String> {
    std::env::var("SEARCH_HUB_ALLOWED_COMMANDS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn command_allowed(command: &str) -> bool {
    let path = Path::new(command);
    if !path.is_absolute() {
        return false;
    }
    let Ok(actual) = path.canonicalize() else {
        return false;
    };
    allowed_commands().iter().any(|entry| {
        Path::new(entry).is_absolute()
            && Path::new(entry)
                .canonicalize()
                .is_ok_and(|allowed| allowed == actual)
    })
}

fn valid_tool_name(tool: &str) -> bool {
    !tool.is_empty()
        && tool.len() <= 64
        && tool
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

pub fn valid_endpoint(endpoint: &str) -> bool {
    let Ok(url) = url::Url::parse(endpoint) else {
        return false;
    };
    url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
        && url.host_str().is_some()
        && (url.scheme() == "https"
            || url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_endpoint() {
        assert!(valid_endpoint("https://search.example/search"));
        assert!(valid_endpoint("http://localhost:8888/search"));
        assert!(!valid_endpoint("not-a-url"));
        assert!(!valid_endpoint("http://example.org/search"));
        assert!(!valid_endpoint("https://user:password@example.org/search"));
    }
    #[test]
    fn seeds_new_providers_disabled_and_preserves_existing_settings() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let sources = store.sources().unwrap();
        for id in ["keenable", "exa", "tavily", "brave"] {
            let source = sources.iter().find(|source| source.id == id).unwrap();
            assert!(!source.enabled, "{id} must opt in to external requests");
            assert_eq!(source.kind, "http");
            assert!(source.endpoint.starts_with("https://"));
        }
        assert!(store.toggle_source("exa", true).unwrap());
        assert!(
            store
                .update_source(
                    "exa",
                    &SourceInput {
                        name: "Research".into(),
                        kind: "http".into(),
                        endpoint: "https://example.org".into(),
                        command: String::new(),
                        args: vec![],
                        tool: String::new(),
                        description: "Custom label".into(),
                        max_results: 8,
                    }
                )
                .unwrap()
        );
        let source = store
            .sources()
            .unwrap()
            .into_iter()
            .find(|source| source.id == "exa")
            .unwrap();
        assert!(source.enabled);
        assert_eq!(source.name, "Research");
        assert_eq!(source.max_results, 8);
        assert_eq!(source.endpoint, "https://api.exa.ai/search");
    }

    #[test]
    fn migrates_existing_source_table() {
        let path = std::env::temp_dir().join(format!(
            "search-hub-legacy-{}-{}.sqlite",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let legacy = Connection::open(&path).unwrap();
        legacy.execute_batch("CREATE TABLE sources (id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT NOT NULL, enabled INTEGER NOT NULL); INSERT INTO sources VALUES ('legacy','Legacy','Old source',1);").unwrap();
        drop(legacy);
        let store = Store::open(&path).unwrap();
        let migrated = store
            .sources()
            .unwrap()
            .into_iter()
            .find(|source| source.id == "legacy")
            .unwrap();
        assert_eq!(migrated.kind, "http");
        assert_eq!(migrated.args, Vec::<String>::new());
        drop(store);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn retains_only_the_latest_thirty_runs() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        for index in 0..32 {
            let response = SearchResponse {
                query: format!("query {index}"),
                results: vec![],
                warnings: vec![],
                mode: "local".into(),
                stats: search_hub_core::filter::FilterStats::default(),
                agent: None,
                trace: search_hub_core::trace::RunTrace {
                    id: format!("run-{index:02}"),
                    started_at_ms: index,
                    total_ms: 1,
                    events: vec![],
                },
            };
            store.save_run(&response).unwrap();
        }
        let runs = store.recent_runs(100).unwrap();
        assert_eq!(runs.len(), 30);
        assert_eq!(runs[0].id, "run-31");
        assert!(store.run("run-00").unwrap().is_none());
        assert!(store.run("run-31").unwrap().is_some());
    }

    #[test]
    fn accepts_chinese_source_metadata_within_character_limits() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let input = SourceInput {
            name: "中".repeat(60),
            description: "文".repeat(200),
            kind: "http".into(),
            endpoint: "https://example.org/search".into(),
            command: String::new(),
            args: vec![],
            tool: String::new(),
            max_results: 15,
        };
        assert!(store.add_source(&input).is_ok());
    }

    #[test]
    fn rejects_unlisted_commands() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let input = SourceInput {
            name: "CLI".into(),
            kind: "cli".into(),
            endpoint: String::new(),
            command: "/bin/echo".into(),
            args: vec!["{query}".into()],
            tool: String::new(),
            description: String::new(),
            max_results: 15,
        };
        if !command_allowed(&input.command) {
            assert!(store.add_source(&input).is_err());
        }
    }
    #[test]
    fn persists_source_and_model() {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let id = store
            .add_source(&SourceInput {
                name: "Custom".into(),
                kind: "http".into(),
                endpoint: "https://example.org/search".into(),
                command: String::new(),
                args: vec![],
                tool: String::new(),
                description: String::new(),
                max_results: 15,
            })
            .unwrap();
        assert!(
            !store
                .sources()
                .unwrap()
                .iter()
                .find(|s| s.id == id)
                .unwrap()
                .enabled
        );
        assert!(store.toggle_source(&id, false).unwrap());
        assert!(
            !store
                .sources()
                .unwrap()
                .into_iter()
                .find(|s| s.id == id)
                .unwrap()
                .enabled
        );
        let model = ModelConfig {
            model: "local-model".into(),
            ..ModelConfig::default()
        };
        store.save_model(&model).unwrap();
        assert_eq!(store.model().unwrap().model, "local-model");
        let mut unsafe_model = model.clone();
        unsafe_model.api_key_env = "EXA_API_KEY".into();
        assert!(store.save_model(&unsafe_model).is_err());
        assert_eq!(store.model().unwrap().api_key_env, "OPENAI_API_KEY");
        unsafe_model.api_key_env = "SEARCH_HUB_MODEL_LOCAL_KEY".into();
        store.save_model(&unsafe_model).unwrap();
        let filter = FilterConfig {
            exclude_terms: vec!["spam".into()],
            ..FilterConfig::default()
        };
        store.save_filter_config(&filter).unwrap();
        assert_eq!(store.filter_config().unwrap().exclude_terms, vec!["spam"]);
        let renamed = SourceInput {
            name: "Renamed".into(),
            kind: "http".into(),
            endpoint: "https://example.org/new".into(),
            command: String::new(),
            args: vec![],
            tool: String::new(),
            description: String::new(),
            max_results: 15,
        };
        assert!(store.update_source(&id, &renamed).unwrap());
        assert_eq!(
            store
                .sources()
                .unwrap()
                .into_iter()
                .find(|source| source.id == id)
                .unwrap()
                .name,
            "Renamed"
        );
        let mut layout = WorkflowLayout::default();
        layout.positions.insert(
            id.clone(),
            search_hub_core::NodePosition { x: 320.0, y: 80.0 },
        );
        store.save_workflow_layout(&layout).unwrap();
        assert_eq!(store.workflow_layout().unwrap().positions[&id].x, 320.0);
        assert!(store.delete_source(&id).unwrap());
        let built_in = SourceInput {
            name: "Wiki (edited)".into(),
            kind: "cli".into(),
            endpoint: String::new(),
            command: "/bin/sh".into(),
            args: vec![],
            tool: String::new(),
            description: "Research articles".into(),
            max_results: 3,
        };
        assert!(store.update_source("wikipedia", &built_in).unwrap());
        let source = store
            .sources()
            .unwrap()
            .into_iter()
            .find(|s| s.id == "wikipedia")
            .unwrap();
        assert_eq!(source.name, "Wiki (edited)");
        assert_eq!(source.description, "Research articles");
        assert_eq!(source.max_results, 3);
        assert_eq!(source.kind, "http");
        assert_eq!(source.command, "");
        assert!(!store.delete_source("wikipedia").unwrap());
    }
}
