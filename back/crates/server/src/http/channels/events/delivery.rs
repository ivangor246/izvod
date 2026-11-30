use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::postgres::Postgres;
use izvod_adapters::telegram::Telegram;
use izvod_application::delivery::{self, Delivery, DeliveryError, ExpectedPublication, PreparationError, SendError};
use serde::Deserialize;

use super::super::{internal_error, telegram::destination_error};

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(in crate::http::channels) enum PublishRequest {
    Object {
        expected_version: i64,
        expected_chat_id: i64,
        expected_bot_id: i64,
    },
}

#[derive(Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::http::channels) enum Resolution {
    Sent { attempt_id: i64, message_id: i64 },
    NotSent { attempt_id: i64 },
}

pub(in crate::http::channels) async fn fetch(
    State(db): State<Postgres>,
    Path((channel, event)): Path<(i32, i64)>,
) -> Result<Json<Delivery>, StatusCode> {
    db.latest_delivery(channel, event)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

pub(in crate::http::channels) async fn publish(
    State(db): State<Postgres>,
    Path((channel, event)): Path<(i32, i64)>,
    Extension(bot): Extension<Telegram>,
    Json(PublishRequest::Object {
        expected_version,
        expected_chat_id,
        expected_bot_id,
    }): Json<PublishRequest>,
) -> Result<Json<Delivery>, (StatusCode, &'static str)> {
    if expected_version <= 0 {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Expected a positive draft version"));
    }
    if expected_chat_id >= 0 || expected_bot_id <= 0 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Expected a negative chat ID and a positive bot ID",
        ));
    }
    let expected = ExpectedPublication {
        version: expected_version,
        chat_id: expected_chat_id,
        bot_id: expected_bot_id,
    };
    delivery::publish(&db, &bot, channel, event, expected)
        .await
        .map(Json)
        .map_err(|error| match error {
            DeliveryError::Missing => (StatusCode::NOT_FOUND, "Draft not found"),
            DeliveryError::Conflict(reason) => (StatusCode::CONFLICT, reason),
            DeliveryError::Prepare(PreparationError::Credential(error)) => destination_error(error),
            DeliveryError::Prepare(PreparationError::DifferentBot) => {
                (StatusCode::CONFLICT, "Relink the channel for this bot")
            }
            DeliveryError::Send(SendError::Rejected) => (StatusCode::BAD_GATEWAY, "Telegram rejected the message"),
            DeliveryError::Send(SendError::Unconfirmed) => {
                (StatusCode::CONFLICT, "Check the Telegram channel before retrying")
            }
            DeliveryError::Storage(error) => (internal_error(error), "Could not access the delivery record"),
        })
}

pub(in crate::http::channels) async fn resolve(
    State(db): State<Postgres>,
    Path((channel, event)): Path<(i32, i64)>,
    Json(resolution): Json<Resolution>,
) -> Result<Json<Delivery>, StatusCode> {
    let (attempt, message) = match resolution {
        Resolution::Sent { attempt_id, message_id } if message_id > 0 => (attempt_id, Some(message_id)),
        Resolution::NotSent { attempt_id } => (attempt_id, None),
        _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    if attempt <= 0 {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    db.resolve_delivery(channel, event, attempt, message)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or(StatusCode::CONFLICT)
}
