use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::middleware::{from_fn_with_state, map_response};
use axum::routing::{get, post};
use axum::{Json, Router};
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::Postgres;
use izvod_application::model_settings::{ModelError, ModelSelection, ModelSettingsStore};
use izvod_application::owner_sessions::OwnerSessions;
use serde::{Deserialize, Serialize};

use super::no_store;
use super::owner_sessions::require_owner;

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
enum ModelBody {
    Object { provider: String, model: String },
}

impl From<ModelSelection> for ModelBody {
    fn from(selection: ModelSelection) -> Self {
        Self::Object {
            provider: selection.provider.as_str().to_owned(),
            model: selection.model().to_owned(),
        }
    }
}

pub(super) fn router(database: Postgres, models: ModelClient) -> Router {
    Router::new()
        .route("/api/v1/settings/model", get(fetch).put(update).delete(clear))
        .with_state(database.clone())
        .route("/api/v1/settings/model/test", post(probe))
        .route_layer(from_fn_with_state(OwnerSessions::new(database.clone()), require_owner))
        .layer(DefaultBodyLimit::max(8192))
        .layer(map_response(no_store))
        .with_state((database, models))
}

async fn probe(State((database, models)): State<(Postgres, ModelClient)>) -> Result<StatusCode, StatusCode> {
    let selection = database
        .model_selection()
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::CONFLICT)?;
    models.probe(&selection).await.map_err(model_error)?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn model_error(error: ModelError) -> StatusCode {
    match error {
        ModelError::MissingCredential => StatusCode::SERVICE_UNAVAILABLE,
        ModelError::InvalidModel => StatusCode::UNPROCESSABLE_ENTITY,
        ModelError::Timeout => StatusCode::GATEWAY_TIMEOUT,
        ModelError::Provider => StatusCode::BAD_GATEWAY,
        ModelError::Storage(error) => internal_error(error),
    }
}

async fn fetch(State(database): State<Postgres>) -> Result<Json<Option<ModelBody>>, StatusCode> {
    let selection = database.model_selection().await.map_err(internal_error)?;
    Ok(Json(selection.map(ModelBody::from)))
}

async fn update(
    State(database): State<Postgres>,
    Json(ModelBody::Object { provider, model }): Json<ModelBody>,
) -> Result<Json<ModelBody>, StatusCode> {
    let selection = ModelSelection::parse(&provider, &model).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    database.set_model_selection(&selection).await.map_err(internal_error)?;
    Ok(Json(selection.into()))
}

async fn clear(State(database): State<Postgres>) -> Result<StatusCode, StatusCode> {
    database.clear_model_selection().await.map_err(internal_error)?;
    Ok(StatusCode::NO_CONTENT)
}

fn internal_error(error: anyhow::Error) -> StatusCode {
    tracing::error!(%error, "Model settings request failed");
    StatusCode::INTERNAL_SERVER_ERROR
}
