use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use izvod_adapters::postgres::{Postgres, SaveSchedule};
use izvod_application::publication_schedule::{PublicationSchedule, WeeklySlot};
use serde::Deserialize;

use super::internal_error;

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum ScheduleBody {
    Object { time_zone: String, slots: Vec<WeeklySlot> },
}

pub(super) async fn fetch(
    State(db): State<Postgres>,
    Path(channel): Path<i32>,
) -> Result<Json<PublicationSchedule>, StatusCode> {
    db.publication_schedule(channel)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

pub(super) async fn update(
    State(db): State<Postgres>,
    Path(channel): Path<i32>,
    Json(ScheduleBody::Object { time_zone, slots }): Json<ScheduleBody>,
) -> Result<Json<PublicationSchedule>, (StatusCode, &'static str)> {
    let schedule = PublicationSchedule { time_zone, slots };
    match db
        .set_publication_schedule(channel, schedule)
        .await
        .map_err(|e| (internal_error(e), "Could not save schedule"))?
    {
        SaveSchedule::Saved(schedule) => Ok(Json(schedule)),
        SaveSchedule::Missing => Err((StatusCode::NOT_FOUND, "Channel not found")),
        SaveSchedule::Invalid(reason) => Err((StatusCode::UNPROCESSABLE_ENTITY, reason)),
    }
}
