mod channels;
mod credentials;
mod model_settings;
mod owner_sessions;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::get;
use izvod_adapters::brave_search::BraveSearch;
use izvod_adapters::documents::DocumentClient;
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::{CredentialStore, Postgres};
use izvod_adapters::telegram::Telegram;
use tower_http::services::{ServeDir, ServeFile};

pub fn router(
    database: Postgres,
    documents: DocumentClient,
    credentials: Option<Arc<CredentialStore>>,
    search: BraveSearch,
    models: ModelClient,
    telegram: Telegram,
) -> Router {
    Router::new()
        .route_service("/", ServeFile::new("dashboard/index.html"))
        .nest_service("/assets", ServeDir::new("dashboard/assets"))
        .route("/health", get(|| async { "ok\n" }))
        .route("/ready", get(ready))
        .with_state(database.clone())
        .merge(channels::router(
            database.clone(),
            documents,
            search,
            models.clone(),
            telegram,
        ))
        .merge(credentials::router(database.clone(), credentials))
        .merge(model_settings::router(database.clone(), models))
        .merge(owner_sessions::router(database))
}

async fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn ready(State(database): State<Postgres>) -> (StatusCode, &'static str) {
    match tokio::time::timeout(Duration::from_secs(2), database.check()).await {
        Ok(Ok(())) => (StatusCode::OK, "ready\n"),
        _ => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable\n"),
    }
}
