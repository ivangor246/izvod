use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::Postgres;
use izvod_application::events::evidence::{EventEvidence, EvidenceError, EvidenceStore, check_event};

use super::internal_error;
use crate::http::model_settings::model_error;

pub(in crate::http::channels) async fn fetch(
    State(database): State<Postgres>,
    Path((channel, event)): Path<(i32, i64)>,
) -> Result<Json<EventEvidence>, StatusCode> {
    database
        .saved_evidence(channel, event)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

pub(in crate::http::channels) async fn check(
    State(database): State<Postgres>,
    Path((channel, event)): Path<(i32, i64)>,
    Extension(models): Extension<ModelClient>,
) -> Result<Json<EventEvidence>, StatusCode> {
    check_event(&database, &models, channel, event)
        .await
        .map(Json)
        .map_err(|error| match error {
            EvidenceError::MissingEvent => StatusCode::NOT_FOUND,
            EvidenceError::MembershipChanged | EvidenceError::MissingModel => StatusCode::CONFLICT,
            EvidenceError::Model(error) => model_error(error),
            EvidenceError::Storage(error) => internal_error(error),
        })
}
