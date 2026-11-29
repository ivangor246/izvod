use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::Postgres;
use izvod_application::events::{self, EventGrouping, GroupingError};
use serde::Deserialize;

use super::internal_error;
use crate::http::model_settings::model_error;

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum Selection {
    Object { material_ids: Vec<i64> },
}

pub(super) async fn preview(
    State(database): State<Postgres>,
    Extension(models): Extension<ModelClient>,
    Path(channel_id): Path<i32>,
    Json(Selection::Object { material_ids }): Json<Selection>,
) -> Result<Json<EventGrouping>, StatusCode> {
    events::preview(&database, &models, channel_id, material_ids)
        .await
        .map(Json)
        .map_err(|error| match error {
            GroupingError::InvalidSelection => StatusCode::UNPROCESSABLE_ENTITY,
            GroupingError::MissingMaterial => StatusCode::NOT_FOUND,
            GroupingError::MissingModel => StatusCode::CONFLICT,
            GroupingError::Storage(error) => internal_error(error),
            GroupingError::Model(error) => model_error(error),
        })
}
