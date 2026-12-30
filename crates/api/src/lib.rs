use actix_files::Files;
use actix_web::{App, HttpResponse, HttpServer, Responder, web};
use futures::{StreamExt, channel::mpsc};
use search_hub_core::{
    ModelConfig, SearchParams, SourceInput, WorkflowLayout, filter::FilterConfig,
};
use search_hub_service::SearchHub;
use serde::Deserialize;
use serde_json::json;
use std::io;

#[derive(Deserialize)]
struct Toggle {
    enabled: bool,
}

async fn search(hub: web::Data<SearchHub>, params: web::Query<SearchParams>) -> impl Responder {
    match hub.search(params.into_inner()).await {
        Ok(result) => HttpResponse::Ok().json(result),
        Err(error) => HttpResponse::BadRequest().json(json!({"error": error})),
    }
}

async fn search_stream(
    hub: web::Data<SearchHub>,
    params: web::Query<SearchParams>,
) -> impl Responder {
    let (sender, receiver) = mpsc::unbounded::<String>();
    let hub = hub.into_inner();
    let params = params.into_inner();
    actix_web::rt::spawn(async move {
        let progress_sender = sender.clone();
        let outcome = hub
            .search_with_progress(
                params,
                move |completed, total, source_id, results, warnings| {
                    let event = json!({
                        "type": "progress", "completed": completed, "total": total,
                        "source_id": source_id, "results": results, "warnings": warnings
                    });
                    let _ = progress_sender.unbounded_send(format!("{event}\n"));
                },
            )
            .await;
        let event = match outcome {
            Ok(result) => json!({"type": "complete", "result": result}),
            Err(error) => json!({"type": "error", "error": error}),
        };
        let _ = sender.unbounded_send(format!("{event}\n"));
    });
    HttpResponse::Ok()
        .content_type("application/x-ndjson; charset=utf-8")
        .insert_header(("Cache-Control", "no-store, no-transform"))
        .insert_header(("X-Accel-Buffering", "no"))
        .streaming(receiver.map(|line| Ok::<_, actix_web::Error>(web::Bytes::from(line))))
}

#[derive(Deserialize)]
struct TestQuery {
    q: String,
}

#[derive(Deserialize)]
struct DraftTest {
    q: String,
    source: SourceInput,
}

async fn source_tests(hub: web::Data<SearchHub>) -> impl Responder {
    match hub.source_tests() {
        Ok(tests) => HttpResponse::Ok().json(tests),
        Err(error) => HttpResponse::InternalServerError().json(json!({"error": error})),
    }
}

async fn test_source(
    hub: web::Data<SearchHub>,
    id: web::Path<String>,
    query: web::Json<TestQuery>,
) -> impl Responder {
    match hub.test_source(&id, &query.q).await {
        Ok(status) => HttpResponse::Ok().json(status),
        Err(error) => HttpResponse::BadRequest().json(json!({"error": error})),
    }
}

async fn test_draft(hub: web::Data<SearchHub>, payload: web::Json<DraftTest>) -> impl Responder {
    match hub.test_draft(&payload.source, &payload.q).await {
        Ok(status) => HttpResponse::Ok().json(status),
        Err(error) => HttpResponse::BadRequest().json(json!({"error": error})),
    }
}

#[derive(Deserialize)]
struct RunListQuery {
    limit: Option<usize>,
}

async fn runs(hub: web::Data<SearchHub>, query: web::Query<RunListQuery>) -> impl Responder {
    match hub.recent_runs(query.limit.unwrap_or(20)) {
        Ok(runs) => HttpResponse::Ok().json(runs),
        Err(error) => HttpResponse::InternalServerError().json(json!({"error": error})),
    }
}

async fn run(hub: web::Data<SearchHub>, id: web::Path<String>) -> impl Responder {
    match hub.run(&id) {
        Ok(Some(result)) => HttpResponse::Ok().json(result),
        Ok(None) => HttpResponse::NotFound().json(json!({"error": "run not found"})),
        Err(error) => HttpResponse::InternalServerError().json(json!({"error": error})),
    }
}

async fn sources(hub: web::Data<SearchHub>) -> impl Responder {
    match hub.sources() {
        Ok(sources) => HttpResponse::Ok().json(sources),
        Err(error) => HttpResponse::InternalServerError().json(json!({"error": error})),
    }
}

async fn add_source(hub: web::Data<SearchHub>, source: web::Json<SourceInput>) -> impl Responder {
    match hub.add_source(&source) {
        Ok(id) => HttpResponse::Created().json(json!({"id": id})),
        Err(error) => HttpResponse::BadRequest().json(json!({"error": error})),
    }
}

async fn update_source(
    hub: web::Data<SearchHub>,
    id: web::Path<String>,
    source: web::Json<SourceInput>,
) -> impl Responder {
    match hub.update_source(&id, &source) {
        Ok(true) => HttpResponse::Ok().json(json!({"ok": true})),
        Ok(false) => HttpResponse::NotFound().json(json!({"error": "custom source not found"})),
        Err(error) => HttpResponse::BadRequest().json(json!({"error": error})),
    }
}

async fn workflow_layout(hub: web::Data<SearchHub>) -> impl Responder {
    match hub.workflow_layout() {
        Ok(layout) => HttpResponse::Ok().json(layout),
        Err(error) => HttpResponse::InternalServerError().json(json!({"error": error})),
    }
}

async fn save_workflow_layout(
    hub: web::Data<SearchHub>,
    layout: web::Json<WorkflowLayout>,
) -> impl Responder {
    match hub.save_workflow_layout(&layout) {
        Ok(()) => HttpResponse::Ok().json(json!({"ok": true})),
        Err(error) => HttpResponse::BadRequest().json(json!({"error": error})),
    }
}

async fn command_policy(hub: web::Data<SearchHub>) -> impl Responder {
    HttpResponse::Ok().json(json!({"allowed": hub.allowed_commands()}))
}

async fn delete_source(hub: web::Data<SearchHub>, id: web::Path<String>) -> impl Responder {
    match hub.delete_source(&id) {
        Ok(true) => HttpResponse::Ok().json(json!({"ok": true})),
        Ok(false) => HttpResponse::NotFound().json(json!({"error": "custom source not found"})),
        Err(error) => HttpResponse::InternalServerError().json(json!({"error": error})),
    }
}

async fn toggle_source(
    hub: web::Data<SearchHub>,
    id: web::Path<String>,
    toggle: web::Json<Toggle>,
) -> impl Responder {
    match hub.toggle_source(&id, toggle.enabled) {
        Ok(true) => HttpResponse::Ok().json(json!({"ok": true})),
        Ok(false) => HttpResponse::NotFound().json(json!({"error": "unknown source"})),
        Err(error) => HttpResponse::InternalServerError().json(json!({"error": error})),
    }
}

async fn model(hub: web::Data<SearchHub>) -> impl Responder {
    match hub.model() {
        Ok(model) => HttpResponse::Ok().json(model),
        Err(error) => HttpResponse::InternalServerError().json(json!({"error": error})),
    }
}

async fn model_status(hub: web::Data<SearchHub>) -> impl Responder {
    match hub.model_ready() {
        Ok(ready) => HttpResponse::Ok().json(json!({"ready": ready})),
        Err(error) => HttpResponse::InternalServerError().json(json!({"error": error})),
    }
}

async fn save_model(hub: web::Data<SearchHub>, config: web::Json<ModelConfig>) -> impl Responder {
    match hub.save_model(&config) {
        Ok(()) => HttpResponse::Ok().json(json!({"ok": true})),
        Err(error) => HttpResponse::BadRequest().json(json!({"error": error})),
    }
}

async fn filter_config(hub: web::Data<SearchHub>) -> impl Responder {
    match hub.filter_config() {
        Ok(config) => HttpResponse::Ok().json(config),
        Err(error) => HttpResponse::InternalServerError().json(json!({"error": error})),
    }
}

async fn save_filter_config(
    hub: web::Data<SearchHub>,
    config: web::Json<FilterConfig>,
) -> impl Responder {
    match hub.save_filter_config(&config) {
        Ok(()) => HttpResponse::Ok().json(json!({"ok": true})),
        Err(error) => HttpResponse::BadRequest().json(json!({"error": error})),
    }
}

pub async fn serve(hub: SearchHub, bind: &str) -> io::Result<()> {
    HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(hub.clone()))
            .route("/api/search", web::get().to(search))
            .route("/api/search/stream", web::get().to(search_stream))
            .route("/api/runs", web::get().to(runs))
            .route("/api/runs/{id}", web::get().to(run))
            .route("/api/sources", web::get().to(sources))
            .route("/api/sources/tests", web::get().to(source_tests))
            .route("/api/sources/test", web::post().to(test_draft))
            .route("/api/sources/{id}/test", web::post().to(test_source))
            .route("/api/sources", web::post().to(add_source))
            .route("/api/sources/policy", web::get().to(command_policy))
            .route("/api/sources/{id}", web::patch().to(toggle_source))
            .route("/api/sources/{id}", web::put().to(update_source))
            .route("/api/sources/{id}", web::delete().to(delete_source))
            .route("/api/workflow/layout", web::get().to(workflow_layout))
            .route("/api/workflow/layout", web::put().to(save_workflow_layout))
            .route("/api/filter", web::get().to(filter_config))
            .route("/api/filter", web::put().to(save_filter_config))
            .route("/api/model/status", web::get().to(model_status))
            .route("/api/model", web::get().to(model))
            .route("/api/model", web::put().to(save_model))
            .service(Files::new("/", "web/dist").index_file("index.html"))
    })
    .bind(bind)?
    .run()
    .await
}
