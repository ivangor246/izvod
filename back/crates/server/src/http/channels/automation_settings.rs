use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::postgres::Postgres;
use serde::{Deserialize, Serialize};

use super::internal_error;

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum Settings {
    Object { enabled: bool },
}

#[derive(Clone, Copy)]
pub(super) enum Task {
    Assessment,
    Classification,
    Preparation,
}

pub(super) async fn fetch(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
    Extension(task): Extension<Task>,
) -> Result<Json<Settings>, StatusCode> {
    let enabled = match task {
        Task::Assessment => database.auto_assess(id).await,
        Task::Classification => database.auto_classify(id).await,
        Task::Preparation => database.auto_prepare(id).await,
    };
    response(enabled)
}

pub(super) async fn update(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
    Extension(task): Extension<Task>,
    Json(Settings::Object { enabled }): Json<Settings>,
) -> Result<Json<Settings>, StatusCode> {
    let saved = match task {
        Task::Assessment => database.set_auto_assess(id, enabled).await,
        Task::Classification => database.set_auto_classify(id, enabled).await,
        Task::Preparation => database.set_auto_prepare(id, enabled).await,
    };
    response(saved)
}

fn response(result: anyhow::Result<Option<bool>>) -> Result<Json<Settings>, StatusCode> {
    let enabled = result.map_err(internal_error)?.ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(Settings::Object { enabled }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_an_explicit_boolean_setting() {
        for invalid in ["{}", "[true]", r#"{"enabled":null}"#, r#"{"enabled":"true"}"#] {
            assert!(Json::<Settings>::from_bytes(invalid.as_bytes()).is_err());
        }
        let value = Json::<Settings>::from_bytes(br#"{"enabled":true}"#).unwrap();
        assert!(matches!(value.0, Settings::Object { enabled: true }));
    }
}
