use std::num::NonZeroU32;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::postgres::Postgres;
use izvod_application::channels::{ChannelStore, CollectionSource};
use izvod_domain::channels::CollectionSchedule;
use serde::{Deserialize, Serialize};

use super::internal_error;

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum ScheduleBody {
    Object {
        // An explicit null selects manual collection. A missing field is an invalid replacement.
        #[serde(deserialize_with = "Option::deserialize")]
        interval_minutes: Option<NonZeroU32>,
    },
}

impl From<CollectionSchedule> for ScheduleBody {
    fn from(schedule: CollectionSchedule) -> Self {
        Self::Object {
            interval_minutes: schedule.interval_minutes,
        }
    }
}

pub(super) async fn fetch(
    State(database): State<Postgres>,
    Extension(source): Extension<CollectionSource>,
    Path(id): Path<i32>,
) -> Result<Json<ScheduleBody>, StatusCode> {
    let schedule = database.collection_schedule(id, source).await.map_err(internal_error)?;
    Ok(Json(schedule.ok_or(StatusCode::NOT_FOUND)?.into()))
}

pub(super) async fn update(
    State(database): State<Postgres>,
    Extension(source): Extension<CollectionSource>,
    Path(id): Path<i32>,
    Json(ScheduleBody::Object { interval_minutes }): Json<ScheduleBody>,
) -> Result<Json<ScheduleBody>, StatusCode> {
    let schedule = database
        .update_collection_schedule(id, source, CollectionSchedule { interval_minutes })
        .await
        .map_err(internal_error)?;
    Ok(Json(schedule.ok_or(StatusCode::NOT_FOUND)?.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_explicit_null_or_positive_whole_minutes() {
        for (value, expected) in [("null", None), ("1", Some(1)), ("4294967295", Some(u32::MAX))] {
            let body = format!(r#"{{"interval_minutes":{value}}}"#);
            let Json(ScheduleBody::Object { interval_minutes }) = Json::from_bytes(body.as_bytes()).unwrap();
            assert_eq!(interval_minutes.map(NonZeroU32::get), expected);
        }
        for body in [
            "{}",
            "[60]",
            r#"{"interval_minutes":0}"#,
            r#"{"interval_minutes":-1}"#,
            r#"{"interval_minutes":1.5}"#,
            r#"{"interval_minutes":4294967296}"#,
            r#"{"interval_minutes":null,"minutes":60}"#,
        ] {
            assert!(Json::<ScheduleBody>::from_bytes(body.as_bytes()).is_err(), "{body}");
        }
    }
}
