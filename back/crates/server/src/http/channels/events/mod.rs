pub(super) mod delivery;
pub(super) mod drafts;
pub(super) mod evidence;

use std::num::NonZeroU8;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::Postgres;
use izvod_application::events::assignment::{self, Assignment, AssignmentStore, Decision};
use izvod_application::events::listing::{EventQueue, EventReader, EventSummary};
use izvod_application::events::{
    self, EventGrouping, EventStore, GroupingError, MergeEvents, ReviewedGroups, SaveEvents, SavedEvent,
};
use serde::{Deserialize, Serialize};

use super::{internal_error, page_parameters};
use crate::http::model_settings::model_error;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ListQuery {
    before_id: Option<i64>,
    limit: Option<NonZeroU8>,
    queue: Option<EventQueue>,
}

pub(super) async fn list(
    State(database): State<Postgres>,
    Path(channel): Path<i32>,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<EventSummary>>, StatusCode> {
    let (before_id, limit) = page_parameters(query.before_id, query.limit)?;
    database
        .list_events(channel, query.queue, before_id, limit)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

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
struct Membership {
    event_id: i64,
}

#[derive(Serialize)]
struct AmbiguousMatches {
    matching_event_ids: Vec<i64>,
}

fn membership(outcome: Assignment) -> Response {
    match outcome {
        Assignment::Assigned(event_id) => Json(Membership { event_id }).into_response(),
        Assignment::Ambiguous(matching_event_ids) => {
            (StatusCode::CONFLICT, Json(AmbiguousMatches { matching_event_ids })).into_response()
        }
        Assignment::Missing => StatusCode::NOT_FOUND.into_response(),
        Assignment::Conflict => StatusCode::CONFLICT.into_response(),
    }
}

pub(super) async fn attach(
    State(database): State<Postgres>,
    Path((channel_id, event_id, material_id)): Path<(i32, i64, i64)>,
) -> Result<Response, StatusCode> {
    database
        .assign(channel_id, material_id, Decision::Reviewed(event_id))
        .await
        .map(membership)
        .map_err(internal_error)
}

pub(super) async fn merge(
    State(database): State<Postgres>,
    Path((channel, target, source)): Path<(i32, i64, i64)>,
) -> Result<Response, StatusCode> {
    match database
        .merge_events(channel, source, target)
        .await
        .map_err(internal_error)?
    {
        MergeEvents::Merged(event_id) => Ok(Json(Membership { event_id }).into_response()),
        MergeEvents::Conflict => Err(StatusCode::CONFLICT),
        MergeEvents::Missing => Err(StatusCode::NOT_FOUND),
    }
}

pub(super) async fn classify(
    State(database): State<Postgres>,
    Extension(models): Extension<ModelClient>,
    Path((channel_id, material_id)): Path<(i32, i64)>,
) -> Result<Response, StatusCode> {
    assignment::classify(&database, &models, channel_id, material_id)
        .await
        .map(membership)
        .map_err(grouping_error)
}

#[cfg(test)]
mod tests {
    use axum::http::Uri;

    use super::*;

    #[tokio::test]
    async fn ambiguous_conflicts_include_the_matching_event_ids() {
        let response = membership(Assignment::Ambiguous(vec![7, 3]));
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let body = axum::body::to_bytes(response.into_body(), 256).await.unwrap();
        assert_eq!(&body[..], br#"{"matching_event_ids":[7,3]}"#);
        let stale = membership(Assignment::Conflict);
        assert_eq!(stale.status(), StatusCode::CONFLICT);
        assert!(axum::body::to_bytes(stale.into_body(), 256).await.unwrap().is_empty());
    }

    #[test]
    fn event_filters_accept_a_queue_together_with_the_page_cursor() {
        let uri = "/events?queue=unconfirmed&before_id=42&limit=1".parse::<Uri>().unwrap();
        let Query(query) = Query::<ListQuery>::try_from_uri(&uri).unwrap();
        assert_eq!(query.queue, Some(EventQueue::Unconfirmed));
        assert_eq!(
            page_parameters(query.before_id, query.limit).unwrap(),
            (Some(42), NonZeroU8::MIN)
        );
        for invalid in ["queue=typo", "queue=review&queue=unconfirmed", "quue=review"] {
            let uri = format!("/events?{invalid}").parse::<Uri>().unwrap();
            assert!(Query::<ListQuery>::try_from_uri(&uri).is_err());
        }
    }
}
