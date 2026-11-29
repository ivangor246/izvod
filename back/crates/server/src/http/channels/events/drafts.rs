use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::Postgres;
use izvod_application::events::drafts::{self, DraftError, DraftStore, DraftVersion, ReviewOutcome, ReviewStatus};
use serde::Deserialize;

use super::internal_error;
use crate::http::model_settings::model_error;

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(in crate::http::channels) enum Generate {
    Object { expected_version: i64 },
}

#[derive(Deserialize)]
pub(in crate::http::channels) struct Revision {
    version: Option<i64>,
}

pub(in crate::http::channels) async fn fetch(
    State(db): State<Postgres>,
    Path((channel, event)): Path<(i32, i64)>,
    Query(query): Query<Revision>,
) -> Result<Json<DraftVersion>, StatusCode> {
    if query.version.is_some_and(|v| v < 1) {
        return Err(StatusCode::BAD_REQUEST);
    }
    db.find_draft(channel, event, query.version)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

pub(in crate::http::channels) async fn generate(
    State(db): State<Postgres>,
    Path((channel, event)): Path<(i32, i64)>,
    Extension(model): Extension<ModelClient>,
    Json(Generate::Object { expected_version }): Json<Generate>,
) -> Result<(StatusCode, Json<DraftVersion>), (StatusCode, &'static str)> {
    if expected_version < 0 {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Expected version must be nonnegative"));
    }
    drafts::generate(&db, &model, channel, event, expected_version)
        .await
        .map(|version| (StatusCode::CREATED, Json(version)))
        .map_err(draft_error)
}

fn draft_error(error: DraftError) -> (StatusCode, &'static str) {
    match error {
        DraftError::MissingEvent => (StatusCode::NOT_FOUND, "Event not found"),
        DraftError::MissingEvidence => (StatusCode::CONFLICT, "Check the event evidence first"),
        DraftError::MissingModel => (StatusCode::CONFLICT, "Select a model first"),
        DraftError::Conflict => (StatusCode::CONFLICT, "Reload the current draft and event settings"),
        DraftError::NoSupportingSource => (StatusCode::CONFLICT, "The report has no supporting source"),
        DraftError::InsufficientSpace => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "Source links exhaust the length limit",
        ),
        DraftError::Model(error) => (model_error(error), "Draft generation failed"),
        DraftError::Storage(error) => (internal_error(error), "Could not access draft storage"),
        DraftError::MissingDraft => (StatusCode::NOT_FOUND, "Draft not found"),
        DraftError::InvalidEdit => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "Use a nonempty plain-text body within the length limit and preserve the source links",
        ),
    }
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(in crate::http::channels) enum Edit {
    Object { expected_version: i64, text: String },
}

pub(in crate::http::channels) async fn edit(
    State(db): State<Postgres>,
    Path((channel, event)): Path<(i32, i64)>,
    Json(Edit::Object { expected_version, text }): Json<Edit>,
) -> Result<(StatusCode, Json<DraftVersion>), (StatusCode, &'static str)> {
    if expected_version < 1 {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Expected version must be positive"));
    }
    let version = drafts::edit(&db, channel, event, expected_version, &text)
        .await
        .map_err(draft_error)?;
    let status = if version.version == expected_version {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(version)))
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(in crate::http::channels) enum Review {
    Object {
        expected_version: i64,
        status: ReviewStatus,
    },
}

pub(in crate::http::channels) async fn review(
    State(db): State<Postgres>,
    Path((channel, event)): Path<(i32, i64)>,
    Json(Review::Object {
        expected_version,
        status,
    }): Json<Review>,
) -> Result<StatusCode, StatusCode> {
    if expected_version < 1 {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    match db
        .review_draft(channel, event, expected_version, status)
        .await
        .map_err(internal_error)?
    {
        ReviewOutcome::Recorded => Ok(StatusCode::NO_CONTENT),
        ReviewOutcome::Missing => Err(StatusCode::NOT_FOUND),
        ReviewOutcome::Conflict => Err(StatusCode::CONFLICT),
    }
}
