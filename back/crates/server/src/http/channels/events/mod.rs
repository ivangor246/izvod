pub(super) mod delivery;
pub(super) mod drafts;
pub(super) mod evidence;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::Postgres;
use izvod_application::events::assignment::{self, Assignment, AssignmentStore, Decision};
use izvod_application::events::{
    self, EventGrouping, EventStore, GroupingError, ReviewedGroups, SaveEvents, SavedEvent,
};
use serde::{Deserialize, Serialize};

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
        .map_err(grouping_error)
}

fn grouping_error(error: GroupingError) -> StatusCode {
    match error {
        GroupingError::InvalidSelection => StatusCode::UNPROCESSABLE_ENTITY,
        GroupingError::MissingMaterial => StatusCode::NOT_FOUND,
        GroupingError::MissingModel => StatusCode::CONFLICT,
        GroupingError::Storage(error) => internal_error(error),
        GroupingError::Model(error) => model_error(error),
    }
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum ReviewedBody {
    Object { groups: Vec<Vec<i64>> },
}

pub(super) async fn save(
    State(database): State<Postgres>,
    Path(channel_id): Path<i32>,
    Json(ReviewedBody::Object { groups }): Json<ReviewedBody>,
) -> Result<(StatusCode, Json<Vec<SavedEvent>>), StatusCode> {
    let reviewed = ReviewedGroups::new(groups).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    match database
        .save_events(channel_id, &reviewed)
        .await
        .map_err(internal_error)?
    {
        SaveEvents::MissingMaterial => Err(StatusCode::NOT_FOUND),
        SaveEvents::MembershipConflict => Err(StatusCode::CONFLICT),
        SaveEvents::Saved { events, created } => {
            let status = if created { StatusCode::CREATED } else { StatusCode::OK };
            Ok((status, Json(events)))
        }
    }
}

pub(super) async fn fetch(
    State(database): State<Postgres>,
    Path((channel_id, event_id)): Path<(i32, i64)>,
) -> Result<Json<SavedEvent>, StatusCode> {
    database
        .find_event(channel_id, event_id)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

#[derive(Serialize)]
pub(super) struct Membership {
    event_id: i64,
}

fn membership(outcome: Assignment) -> Result<Json<Membership>, StatusCode> {
    match outcome {
        Assignment::Assigned(event_id) => Ok(Json(Membership { event_id })),
        Assignment::Missing => Err(StatusCode::NOT_FOUND),
        Assignment::Conflict => Err(StatusCode::CONFLICT),
    }
}

pub(super) async fn attach(
    State(database): State<Postgres>,
    Path((channel_id, event_id, material_id)): Path<(i32, i64, i64)>,
) -> Result<Json<Membership>, StatusCode> {
    membership(
        database
            .assign(channel_id, material_id, Decision::Reviewed(event_id))
            .await
            .map_err(internal_error)?,
    )
}

pub(super) async fn classify(
    State(database): State<Postgres>,
    Extension(models): Extension<ModelClient>,
    Path((channel_id, material_id)): Path<(i32, i64)>,
) -> Result<Json<Membership>, StatusCode> {
    membership(
        assignment::classify(&database, &models, channel_id, material_id)
            .await
            .map_err(grouping_error)?,
    )
}
