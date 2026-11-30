mod automation_settings;
mod collection_schedule;
mod events;
mod evidence;
mod materials;
mod publication;
mod publication_schedule;
mod rss;
mod search;
mod telegram;

use std::num::NonZeroU8;

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::middleware::{from_fn_with_state, map_response};
use axum::routing::{delete, get, post, put};
use axum::{Extension, Json, Router};
use izvod_adapters::brave_search::BraveSearch;
use izvod_adapters::documents::DocumentClient;
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::Postgres;
use izvod_adapters::telegram::Telegram;
use izvod_application::channels::{ChannelStore, CollectionSource};
use izvod_application::owner_sessions::OwnerSessions;
use izvod_domain::channels::{Channel, ChannelSettings};
use serde::{Deserialize, Serialize};

use super::no_store;
use super::owner_sessions::require_owner;

#[derive(Deserialize)]
#[serde(untagged)]
enum ChannelSettingsRequest {
    Object { name: String, topic: String },
}

impl ChannelSettingsRequest {
    fn into_settings(self) -> Result<ChannelSettings, (StatusCode, String)> {
        let Self::Object { name, topic } = self;
        ChannelSettings::new(&name, &topic).map_err(|error| (StatusCode::UNPROCESSABLE_ENTITY, error.to_string()))
    }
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

pub(super) fn router(
    database: Postgres,
    documents: DocumentClient,
    search: BraveSearch,
    models: ModelClient,
    bot: Telegram,
) -> Router {
    let sessions = OwnerSessions::new(database.clone());
    let schedule = get(collection_schedule::fetch).put(collection_schedule::update);
    Router::new()
        .route("/api/v1/channels", get(list).post(create))
        .route("/api/v1/channels/{id}", get(fetch).put(update))
        .route(
            "/api/v1/channels/{id}/telegram-destination",
            get(telegram::fetch)
                .put(telegram::link)
                .delete(telegram::unlink)
                .layer(Extension(bot.clone())),
        )
        .merge(
            Router::new()
                .route("/api/v1/channels/{id}/web-search", post(search::preview))
                .route(
                    "/api/v1/channels/{id}/web-search/collect",
                    post(search::collect).layer(Extension(documents.clone())),
                )
                .layer(Extension(search)),
        )
        .route(
            "/api/v1/channels/{id}/collection-schedule",
            schedule.clone().layer(Extension(CollectionSource::Rss)),
        )
        .route(
            "/api/v1/channels/{id}/web-search/schedule",
            schedule.layer(Extension(CollectionSource::WebSearch)),
        )
        .route(
            "/api/v1/channels/{id}/assessment-settings",
            get(automation_settings::fetch)
                .put(automation_settings::update)
                .layer(Extension(automation_settings::Task::Assessment)),
        )
        .route(
            "/api/v1/channels/{id}/classification-settings",
            get(automation_settings::fetch)
                .put(automation_settings::update)
                .layer(Extension(automation_settings::Task::Classification)),
        )
        .route(
            "/api/v1/channels/{id}/preparation-settings",
            get(automation_settings::fetch)
                .put(automation_settings::update)
                .layer(Extension(automation_settings::Task::Preparation)),
        )
        .route(
            "/api/v1/channels/{id}/events/{event_id}/materials/{material_id}",
            put(events::attach),
        )
        .route(
            "/api/v1/channels/{id}/materials/{material_id}/classify",
            post(events::classify).layer(Extension(models.clone())),
        )
        .route(
            "/api/v1/channels/{id}/events/{event_id}/merged-events/{source_id}",
            put(events::merge),
        )
        .route("/api/v1/channels/{id}/events", get(events::list).post(events::save))
        .route("/api/v1/channels/{id}/events/{event_id}", get(events::fetch))
        .route(
            "/api/v1/channels/{id}/events/{event_id}/draft",
            get(events::drafts::fetch)
                .put(events::drafts::edit)
                .post(events::drafts::generate)
                .layer(Extension(models.clone())),
        )
        .route(
            "/api/v1/channels/{id}/events/{event_id}/delivery",
            get(events::delivery::fetch)
                .post(events::delivery::publish)
                .put(events::delivery::resolve)
                .layer(Extension(bot)),
        )
        .route(
            "/api/v1/channels/{id}/events/{event_id}/draft/review",
            put(events::drafts::review),
        )
        .route(
            "/api/v1/channels/{id}/events/{event_id}/evidence",
            get(events::evidence::fetch)
                .post(events::evidence::check)
                .layer(Extension(models.clone())),
        )
        .route(
            "/api/v1/channels/{id}/events/preview",
            post(events::preview).layer(Extension(models.clone())),
        )
        .route(
            "/api/v1/channels/{id}/materials",
            get(materials::list)
                .post(materials::import)
                .layer(Extension(documents.clone())),
        )
        .route("/api/v1/channels/{id}/materials/{material_id}", get(materials::fetch))
        .route(
            "/api/v1/channels/{id}/materials/{material_id}/assessment",
            get(materials::saved_assessment)
                .post(materials::assess)
                .layer(Extension(models)),
        )
        .route("/api/v1/channels/{id}/rss-sources", get(rss::list).post(rss::add))
        .route("/api/v1/channels/{id}/rss-sources/{source_id}", delete(rss::remove))
        .route(
            "/api/v1/channels/{id}/rss-sources/{source_id}/authority",
            put(rss::set_authority),
        )
        .route(
            "/api/v1/channels/{id}/rss-sources/{source_id}/entries",
            get(rss::entries).post(rss::collect).layer(Extension(documents)),
        )
        .route(
            "/api/v1/channels/{id}/evidence-policy",
            get(evidence::fetch).put(evidence::update),
        )
        .route(
            "/api/v1/channels/{id}/publication-schedule",
            get(publication_schedule::fetch).put(publication_schedule::update),
        )
        .route(
            "/api/v1/channels/{id}/publication-settings",
            get(publication::fetch).put(publication::update),
        )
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
    Json(request): Json<ChannelSettingsRequest>,
) -> Result<(StatusCode, Json<ChannelResponse>), (StatusCode, String)> {
    let channel = database
        .insert_channel(request.into_settings()?)
        .await
        .map_err(|error| (internal_error(error), String::new()))?;
    Ok((StatusCode::CREATED, Json(channel.into())))
}

async fn fetch(State(database): State<Postgres>, Path(id): Path<i32>) -> Result<Json<ChannelResponse>, StatusCode> {
    let channel = database
        .find_channel(id)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(channel.into()))
}

async fn update(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
    Json(request): Json<ChannelSettingsRequest>,
) -> Result<Json<ChannelResponse>, (StatusCode, String)> {
    let channel = database
        .update_channel(id, request.into_settings()?)
        .await
        .map_err(|error| (internal_error(error), String::new()))?
        .ok_or((StatusCode::NOT_FOUND, String::new()))?;
    Ok(Json(channel.into()))
}

fn page_parameters(before_id: Option<i64>, limit: Option<NonZeroU8>) -> Result<(Option<i64>, NonZeroU8), StatusCode> {
    let limit = limit.unwrap_or(NonZeroU8::new(50).unwrap());
    if limit.get() > 100 || before_id.is_some_and(|id| id <= 0) {
        return Err(StatusCode::BAD_REQUEST);
    }
    Ok((before_id, limit))
}

fn internal_error(error: anyhow::Error) -> StatusCode {
    tracing::error!(error = %format_args!("{error:#}"), "Channel request failed");
    StatusCode::INTERNAL_SERVER_ERROR
}

#[cfg(test)]
mod tests {
    use super::ChannelSettingsRequest;
    use axum::Json;

    #[test]
    fn channel_settings_require_a_json_object() {
        assert!(Json::<ChannelSettingsRequest>::from_bytes(br#"{"name":"News","topic":"Science"}"#).is_ok());
        assert!(Json::<ChannelSettingsRequest>::from_bytes(br#"["News","Science"]"#).is_err());
    }
}
