use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::postgres::Postgres;
use izvod_adapters::telegram::Telegram;
use izvod_application::telegram::{
    ChatReference, DestinationError, DestinationSettings, DestinationStore, set_destination,
};
use serde::Deserialize;

use super::internal_error;

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum LinkRequest {
    Object { chat_id: ChatReference },
}

pub(super) async fn fetch(
    State(db): State<Postgres>,
    Path(channel): Path<i32>,
) -> Result<Json<DestinationSettings>, StatusCode> {
    db.telegram_settings(channel)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

pub(super) async fn link(
    State(db): State<Postgres>,
    Path(channel): Path<i32>,
    Extension(bot): Extension<Telegram>,
    Json(LinkRequest::Object { chat_id }): Json<LinkRequest>,
) -> Result<Json<DestinationSettings>, (StatusCode, &'static str)> {
    set_destination(&db, &bot, channel, Some(&chat_id))
        .await
        .map(Json)
        .map_err(destination_error)
}

pub(super) async fn unlink(
    State(db): State<Postgres>,
    Path(channel): Path<i32>,
    Extension(bot): Extension<Telegram>,
) -> Result<StatusCode, (StatusCode, &'static str)> {
    set_destination(&db, &bot, channel, None)
        .await
        .map_err(destination_error)?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn destination_error(error: DestinationError) -> (StatusCode, &'static str) {
    match error {
        DestinationError::MissingChannel => (StatusCode::NOT_FOUND, "Channel not found"),
        DestinationError::Changed => (StatusCode::CONFLICT, "Reload the Telegram destination"),
        DestinationError::InvalidChat => (StatusCode::UNPROCESSABLE_ENTITY, "Choose a Telegram channel"),
        DestinationError::MissingCredential => (StatusCode::SERVICE_UNAVAILABLE, "Configure the Telegram bot token"),
        DestinationError::InvalidCredential => (StatusCode::UNPROCESSABLE_ENTITY, "Telegram rejected the bot token"),
        DestinationError::CannotPost => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "Check the channel and bot posting rights",
        ),
        DestinationError::Provider => (StatusCode::BAD_GATEWAY, "Telegram verification failed"),
        DestinationError::Storage(error) => (internal_error(error), "Could not access Telegram settings"),
    }
}
