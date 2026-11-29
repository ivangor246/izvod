use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::postgres::Postgres;
use izvod_adapters::rss::FeedClient;
use izvod_application::rss::collection::{self, CollectionError};
use izvod_application::rss::{AddSourceResult, RssSourceStore};
use izvod_domain::rss::{FeedEntry, FeedUrl, RssSource};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::internal_error;

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum SourceRequest {
    Object {
        url: String,
        #[serde(default)]
        authoritative: bool,
    },
}

#[derive(Serialize)]
pub(super) struct SourceResponse {
    id: i32,
    url: String,
    authoritative: bool,
}

impl From<RssSource> for SourceResponse {
    fn from(source: RssSource) -> Self {
        Self {
            id: source.id,
            url: source.url.as_str().to_owned(),
            authoritative: source.authoritative,
        }
    }
}

#[derive(Serialize)]
pub(super) struct EntryResponse {
    article_url: String,
    title: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
}

impl From<FeedEntry> for EntryResponse {
    fn from(entry: FeedEntry) -> Self {
        Self {
            article_url: entry.article_url.as_str().to_owned(),
            title: entry.title,
            body: entry.body,
            published_at: entry
                .published_at
                .and_then(|date| Timestamp::try_from(date).ok())
                .map(|ts| ts.to_string()),
        }
    }
}

pub(super) async fn entries(
    State(database): State<Postgres>,
    Extension(feeds): Extension<FeedClient>,
    Path((channel_id, source_id)): Path<(i32, i32)>,
) -> Result<Json<Vec<EntryResponse>>, StatusCode> {
    let entries = collection::load_entries(&database, &feeds, channel_id, source_id)
        .await
        .map_err(|error| collection_error(error, channel_id, source_id))?;
    Ok(Json(entries.into_iter().map(EntryResponse::from).collect()))
}

#[derive(Serialize)]
pub(super) struct CollectionResponse {
    inserted: u64,
}

pub(super) async fn collect(
    State(database): State<Postgres>,
    Extension(feeds): Extension<FeedClient>,
    Path((channel_id, source_id)): Path<(i32, i32)>,
) -> Result<Json<CollectionResponse>, StatusCode> {
    let inserted = collection::collect(&database, &feeds, channel_id, source_id)
        .await
        .map_err(|error| collection_error(error, channel_id, source_id))?;
    Ok(Json(CollectionResponse { inserted }))
}

fn collection_error(error: CollectionError, channel_id: i32, source_id: i32) -> StatusCode {
    match error {
        CollectionError::SourceNotFound => StatusCode::NOT_FOUND,
        CollectionError::Storage(error) => internal_error(error),
        CollectionError::Feed(error) => {
            tracing::warn!(channel_id, source_id, %error, "Could not load feed entries");
            StatusCode::BAD_GATEWAY
        }
    }
}

pub(super) async fn add(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
    Json(SourceRequest::Object { url, authoritative }): Json<SourceRequest>,
) -> Result<(StatusCode, Json<SourceResponse>), StatusCode> {
    let url = FeedUrl::parse(&url).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    match database
        .add_source(id, url, authoritative)
        .await
        .map_err(internal_error)?
    {
        AddSourceResult::Added(source) => Ok((StatusCode::CREATED, Json(source.into()))),
        AddSourceResult::AlreadySubscribed => Err(StatusCode::CONFLICT),
        AddSourceResult::ChannelNotFound => Err(StatusCode::NOT_FOUND),
    }
}

pub(super) async fn list(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
) -> Result<Json<Vec<SourceResponse>>, StatusCode> {
    let sources = database
        .list_sources(id)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(sources.into_iter().map(SourceResponse::from).collect()))
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum AuthorityRequest {
    Object { authoritative: bool },
}

pub(super) async fn set_authority(
    State(database): State<Postgres>,
    Path((channel, source)): Path<(i32, i32)>,
    Json(AuthorityRequest::Object { authoritative }): Json<AuthorityRequest>,
) -> Result<Json<SourceResponse>, StatusCode> {
    let updated = database
        .set_authority(channel, source, authoritative)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(updated.into()))
}

pub(super) async fn remove(
    State(database): State<Postgres>,
    Path((channel_id, source_id)): Path<(i32, i32)>,
) -> Result<StatusCode, StatusCode> {
    let removed = database
        .remove_source(channel_id, source_id)
        .await
        .map_err(internal_error)?;
    if removed {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}
