use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::middleware::{from_fn_with_state, map_response};
use axum::routing::get;
use axum::{Json, Router};
use izvod_adapters::postgres::Postgres;
use izvod_application::model_settings::{ModelSelection, ModelSettingsStore};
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

pub(super) fn router(database: Postgres) -> Router {
    Router::new()
        .route("/api/v1/settings/model", get(fetch).put(update).delete(clear))
        .route_layer(from_fn_with_state(OwnerSessions::new(database.clone()), require_owner))
        .layer(DefaultBodyLimit::max(8192))
        .layer(map_response(no_store))
        .with_state(database)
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
