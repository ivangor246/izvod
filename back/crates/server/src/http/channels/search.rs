use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::brave_search::BraveSearch;
use izvod_adapters::documents::DocumentClient;
use izvod_adapters::postgres::Postgres;
use izvod_application::channels::ChannelStore;
use izvod_application::search::collection;
use izvod_application::search::{SearchError, SearchResult, WebSearch};
use izvod_domain::channels::Channel;
use serde::Serialize;

use super::internal_error;

#[derive(Serialize)]
pub(super) struct ResultResponse {
    article_url: String,
    title: String,
    description: Option<String>,
}

impl From<SearchResult> for ResultResponse {
    fn from(hit: SearchResult) -> Self {
        Self {
            article_url: hit.article_url.as_str().to_owned(),
            title: hit.title,
            description: hit.description,
        }
    }
}

pub(super) async fn preview(
    State(database): State<Postgres>,
    Extension(search): Extension<BraveSearch>,
    Path(id): Path<i32>,
) -> Result<Json<Vec<ResultResponse>>, StatusCode> {
    let channel = channel(&database, id).await?;
    let results = search
        .search(channel.settings.topic())
        .await
        .map_err(|error| search_error(id, error))?;
    Ok(Json(results.into_iter().map(ResultResponse::from).collect()))
}

#[derive(Serialize)]
pub(super) struct CollectionResponse {
    inserted: usize,
    skipped: usize,
    failed_urls: Vec<String>,
}

pub(super) async fn collect(
    State(database): State<Postgres>,
    Extension(search): Extension<BraveSearch>,
    Extension(documents): Extension<DocumentClient>,
    Path(id): Path<i32>,
) -> Result<Json<CollectionResponse>, StatusCode> {
    let channel = channel(&database, id).await?;
    let report = collection::search_and_collect(&database, &documents, &search, id, channel.settings.topic())
        .await
        .map_err(|error| search_error(id, error))?;
    Ok(Json(CollectionResponse {
        inserted: report.inserted,
        skipped: report.skipped,
        failed_urls: report.failed_urls,
    }))
}

async fn channel(database: &Postgres, id: i32) -> Result<Channel, StatusCode> {
    database
        .find_channel(id)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::NOT_FOUND)
}

fn search_error(id: i32, error: SearchError) -> StatusCode {
    match error {
        SearchError::NotConfigured => StatusCode::SERVICE_UNAVAILABLE,
        SearchError::Storage(error) => internal_error(error),
        SearchError::Provider(error) => {
            tracing::warn!(channel_id = id, %error, "Channel web search failed");
            StatusCode::BAD_GATEWAY
        }
    }
}
