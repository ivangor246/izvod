use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::middleware::{from_fn_with_state, map_response};
use axum::routing::get;
use axum::{Extension, Json, Router};
use izvod_adapters::postgres::{CredentialStore, Postgres};
use izvod_application::credentials::CredentialId;
use izvod_application::owner_sessions::OwnerSessions;
use serde::{Deserialize, Serialize};

use super::no_store;
use super::owner_sessions::require_owner;

type Store = Option<Arc<CredentialStore>>;

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum CredentialRequest {
    Object { api_key: String },
}

#[derive(Serialize)]
struct CredentialStatus {
    configured: bool,
}

pub(super) fn router(database: Postgres, credentials: Store) -> Router {
    let mut routes = Router::new();
    for id in CredentialId::ALL {
        let path = format!("/api/v1/integrations/{}/credential", id.as_str());
        routes = routes.route(&path, get(status).put(save).delete(remove).layer(Extension(id)));
    }
    routes
        .route_layer(from_fn_with_state(OwnerSessions::new(database), require_owner))
        .layer(DefaultBodyLimit::max(8192))
        .layer(map_response(no_store))
        .with_state(credentials)
}

async fn status(
    State(store): State<Store>,
    Extension(id): Extension<CredentialId>,
) -> Result<Json<CredentialStatus>, StatusCode> {
    let store = store.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let configured = store.load(id).await.map_err(internal_error)?.is_some();
    Ok(Json(CredentialStatus { configured }))
}

async fn save(
    State(store): State<Store>,
    Extension(id): Extension<CredentialId>,
    body: Result<Json<CredentialRequest>, JsonRejection>,
) -> Result<StatusCode, StatusCode> {
    let store = store.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let Json(CredentialRequest::Object { api_key }) = body.map_err(|err| err.status())?;
    if api_key.is_empty() || !api_key.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    store.save(id, api_key).await.map_err(internal_error)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(State(store): State<Store>, Extension(id): Extension<CredentialId>) -> Result<StatusCode, StatusCode> {
    let store = store.ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    store.remove(id).await.map_err(internal_error)?;
    Ok(StatusCode::NO_CONTENT)
}

fn internal_error(error: anyhow::Error) -> StatusCode {
    tracing::error!(%error, "Integration credential request failed");
    StatusCode::INTERNAL_SERVER_ERROR
}
