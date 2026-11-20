mod owner_sessions;

use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use izvod_adapters::postgres::Postgres;

pub fn router(database: Postgres) -> Router {
    Router::new()
        .route("/health", get(|| async { "ok\n" }))
        .route("/ready", get(ready))
        .with_state(database.clone())
        .merge(owner_sessions::router(database))
}

async fn ready(State(database): State<Postgres>) -> (StatusCode, &'static str) {
    match tokio::time::timeout(Duration::from_secs(2), database.check()).await {
        Ok(Ok(())) => (StatusCode::OK, "ready\n"),
        _ => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable\n"),
    }
}
