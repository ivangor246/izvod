use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use izvod_adapters::postgres::Postgres;
use izvod_application::channels::ChannelStore;
use izvod_domain::publication_settings::PublicationSettings;
use serde::{Deserialize, Serialize};

use super::internal_error;

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
pub(super) enum PublicationSettingsBody {
    Object {
        language: String,
        style: String,
        max_characters: i32,
    },
}

impl From<PublicationSettings> for PublicationSettingsBody {
    fn from(settings: PublicationSettings) -> Self {
        Self::Object {
            language: settings.language().to_owned(),
            style: settings.style().to_owned(),
            max_characters: settings.max_characters(),
        }
    }
}

pub(super) async fn fetch(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
) -> Result<Json<PublicationSettingsBody>, StatusCode> {
    let settings = database
        .publication_settings(id)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(settings.into()))
}

pub(super) async fn update(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
    Json(PublicationSettingsBody::Object {
        language,
        style,
        max_characters,
    }): Json<PublicationSettingsBody>,
) -> Result<Json<PublicationSettingsBody>, (StatusCode, String)> {
    let settings = PublicationSettings::new(&language, &style, max_characters)
        .map_err(|error| (StatusCode::UNPROCESSABLE_ENTITY, error.to_string()))?;
    let saved = database
        .update_publication_settings(id, settings)
        .await
        .map_err(|error| (internal_error(error), String::new()))?
        .ok_or((StatusCode::NOT_FOUND, String::new()))?;
    Ok(Json(saved.into()))
}
