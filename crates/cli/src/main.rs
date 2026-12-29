mod mcp;

use clap::{Parser, Subcommand};
use search_hub_core::SearchParams;
use search_hub_service::SearchHub;
use search_hub_storage::Store;
use std::{io, path::PathBuf};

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
        } => {
            let params = SearchParams {
                q: query,
                sources,
                limit: Some(limit),
                mode: ai.then(|| "ai".into()),
            };
            let response = hub.search(params).await.map_err(io::Error::other)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&response).map_err(io::Error::other)?
            );
        }
        Command::Mcp => mcp::run(hub).await?,
    }
    Ok(())
}
