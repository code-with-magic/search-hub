mod mcp;

use clap::{Parser, Subcommand};
use search_hub_core::SearchParams;
use search_hub_service::SearchHub;
use search_hub_storage::Store;
use std::{
    io::{self, Write},
    path::PathBuf,
};

#[derive(Parser)]
#[command(name = "search-hub", about = "Multi-source search hub")]
struct Args {
    #[arg(long, env = "SEARCH_HUB_DB", default_value = "data/search-hub.sqlite")]
    db: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Serve {
        #[arg(long, default_value = "127.0.0.1:8080")]
        bind: String,
    },
    Search {
        query: String,
        #[arg(long)]
        sources: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        ai: bool,
        #[arg(long)]
        quiet: bool,
    },
    Sources,
    Mcp,
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let args = Args::parse();
    let hub = SearchHub::new(Store::open(&args.db).map_err(io::Error::other)?)
        .map_err(io::Error::other)?;
    match args.command {
        Command::Serve { bind } => search_hub_api::serve(hub, &bind).await?,
        Command::Sources => println!(
            "{}",
            serde_json::to_string_pretty(&hub.sources().map_err(io::Error::other)?)
                .map_err(io::Error::other)?
        ),
        Command::Search {
            query,
            sources,
            limit,
            ai,
            quiet,
        } => {
            let selected = sources.as_ref().map(|value| {
                value
                    .split(',')
                    .map(str::trim)
                    .collect::<std::collections::HashSet<_>>()
            });
            let source_names = hub
                .sources()
                .map_err(io::Error::other)?
                .into_iter()
                .filter(|source| {
                    source.enabled
                        && selected
                            .as_ref()
                            .is_none_or(|ids| ids.contains(source.id.as_str()))
                })
                .map(|source| (source.id, source.name))
                .collect::<Vec<_>>();
            if !quiet {
                for (_, name) in &source_names {
                    let _ = writeln!(io::stderr().lock(), "{name} ... 建立连接 → 等待结果");
                }
            }
            let params = SearchParams {
                q: query,
                sources,
                limit: Some(limit),
                mode: ai.then(|| "ai".into()),
            };
            if !quiet && source_names.is_empty() {
                let _ = writeln!(
                    io::stderr().lock(),
                    "没有已启用的匹配来源 → 筛选去重 → 输出"
                );
            }
            let mut warning_count = 0;
            let response = hub
                .search_with_progress(params, |completed, total, id, hits, warnings| {
                    if !quiet {
                        let name = source_names
                            .iter()
                            .find(|(source_id, _)| source_id == id)
                            .map(|(_, name)| name.as_str())
                            .unwrap_or(id);
                        let failure = warnings.len() > warning_count;
                        warning_count = warnings.len();
                        let _ = writeln!(
                            io::stderr().lock(),
                            "{name} ... {} ({completed}/{total} 个来源，当前 {} 条结果)",
                            if failure { "失败" } else { "完成" },
                            hits.len()
                        );
                        if completed == total {
                            let _ = writeln!(
                                io::stderr().lock(),
                                "全部来源完成 → 汇总 → 筛选去重 → 输出"
                            );
                        }
                    }
                })
                .await
                .map_err(io::Error::other)?;
            if !quiet {
                let _ = writeln!(
                    io::stderr().lock(),
                    "已完成：{} 条结果，耗时 {} 毫秒",
                    response.results.len(),
                    response.trace.total_ms
                );
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&response).map_err(io::Error::other)?
            );
        }
        Command::Mcp => mcp::run(hub).await?,
    }
    Ok(())
}
