use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use izvod_adapters::postgres::Postgres;
use izvod_application::rss::{AddSourceResult, RssSourceStore};
use izvod_domain::rss::{FeedUrl, RssSource};
use serde::{Deserialize, Serialize};

use super::internal_error;

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum SourceRequest {
    Object { url: String },
}

#[derive(Serialize)]
pub(super) struct SourceResponse {
    id: i32,
    url: String,
}

impl From<RssSource> for SourceResponse {
    fn from(source: RssSource) -> Self {
        Self {
            id: source.id,
            url: source.url.as_str().to_owned(),
        }
    }
}

pub(super) async fn add(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
    Json(SourceRequest::Object { url }): Json<SourceRequest>,
) -> Result<(StatusCode, Json<SourceResponse>), StatusCode> {
    let url = FeedUrl::parse(&url).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;
    match database.add_source(id, url).await.map_err(internal_error)? {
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

pub(super) async fn remove(
    State(database): State<Postgres>,
    Path((channel_id, source_id)): Path<(i32, i32)>,
) -> Result<StatusCode, StatusCode> {
    let removed = database.remove_source(channel_id, source_id).await.map_err(internal_error)?;
    if removed {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}
