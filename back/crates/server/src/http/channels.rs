use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::middleware::{from_fn_with_state, map_response};
use axum::routing::get;
use axum::{Json, Router};
use izvod_adapters::postgres::Postgres;
use izvod_application::channels::ChannelStore;
use izvod_application::owner_sessions::OwnerSessions;
use izvod_domain::channels::{Channel, ChannelSettings};
use serde::{Deserialize, Serialize};

use super::no_store;
use super::owner_sessions::require_owner;

#[derive(Deserialize)]
#[serde(untagged)]
enum CreateChannelRequest {
    Object { name: String, topic: String },
}

#[derive(Serialize)]
struct ChannelResponse {
    id: i32,
    name: String,
    topic: String,
}

impl From<Channel> for ChannelResponse {
    fn from(channel: Channel) -> Self {
        Self {
            id: channel.id,
            name: channel.settings.name().to_owned(),
            topic: channel.settings.topic().to_owned(),
        }
    }
}

pub(super) fn router(database: Postgres) -> Router {
    let sessions = OwnerSessions::new(database.clone());
    Router::new()
        .route("/api/v1/channels", get(list).post(create))
        .route_layer(from_fn_with_state(sessions, require_owner))
        .layer(DefaultBodyLimit::max(32 * 1024))
        .layer(map_response(no_store))
        .with_state(database)
}

async fn list(State(database): State<Postgres>) -> Result<Json<Vec<ChannelResponse>>, StatusCode> {
    let channels = database.list_channels().await.map_err(internal_error)?;
    Ok(Json(channels.into_iter().map(ChannelResponse::from).collect()))
}

async fn create(
    State(database): State<Postgres>,
    Json(CreateChannelRequest::Object { name, topic }): Json<CreateChannelRequest>,
) -> Result<(StatusCode, Json<ChannelResponse>), (StatusCode, String)> {
    let settings =
        ChannelSettings::new(&name, &topic).map_err(|error| (StatusCode::UNPROCESSABLE_ENTITY, error.to_string()))?;
    let channel = database
        .insert_channel(settings)
        .await
        .map_err(|error| (internal_error(error), String::new()))?;
    Ok((StatusCode::CREATED, Json(channel.into())))
}

fn internal_error(error: anyhow::Error) -> StatusCode {
    tracing::error!(error = %format_args!("{error:#}"), "Channel request failed");
    StatusCode::INTERNAL_SERVER_ERROR
}

#[cfg(test)]
mod tests {
    use super::CreateChannelRequest;
    use axum::Json;

    #[test]
    fn channel_creation_requires_a_json_object() {
        assert!(Json::<CreateChannelRequest>::from_bytes(br#"{"name":"News","topic":"Science"}"#).is_ok());
        assert!(Json::<CreateChannelRequest>::from_bytes(br#"["News","Science"]"#).is_err());
    }
}
