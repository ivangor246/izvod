use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use izvod_adapters::postgres::Postgres;
use serde::{Deserialize, Serialize};

use super::internal_error;

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum Settings {
    Object { enabled: bool },
}

pub(super) async fn fetch(State(database): State<Postgres>, Path(id): Path<i32>) -> Result<Json<Settings>, StatusCode> {
    let enabled = database
        .auto_assess(id)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(Settings::Object { enabled }))
}

pub(super) async fn update(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
    Json(Settings::Object { enabled }): Json<Settings>,
) -> Result<Json<Settings>, StatusCode> {
    let enabled = database
        .set_auto_assess(id, enabled)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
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
