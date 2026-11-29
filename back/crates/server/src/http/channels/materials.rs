use std::num::NonZeroU8;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::documents::DocumentClient;
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::Postgres;
use izvod_application::assessment::{self, AssessmentError, AssessmentStore, MaterialAssessment, SavedAssessment};
use izvod_application::channels::ChannelStore;
use izvod_application::materials::collection::{ArticleError, SavedArticle, collect_article};
use izvod_application::materials::{MaterialQueue, MaterialReader, MaterialSummary};
use izvod_domain::web_url::WebUrl;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{internal_error, page_parameters};
use crate::http::model_settings::model_error;

#[derive(Deserialize)]
pub(super) struct Page {
    queue: Option<MaterialQueue>,
    before_id: Option<i64>,
    limit: Option<NonZeroU8>,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum ImportRequest {
    Article { article_url: String },
}

impl ImportRequest {
    fn url(self) -> Result<WebUrl, StatusCode> {
        let Self::Article { article_url } = self;
        WebUrl::parse(&article_url).ok_or(StatusCode::UNPROCESSABLE_ENTITY)
    }
}

#[derive(Serialize)]
pub(super) struct ImportedMaterial {
    id: i64,
}

pub(super) async fn import(
    State(database): State<Postgres>,
    Extension(documents): Extension<DocumentClient>,
    Path(channel_id): Path<i32>,
    Json(request): Json<ImportRequest>,
) -> Result<(StatusCode, Json<ImportedMaterial>), StatusCode> {
    let url = request.url()?;
    database
        .find_channel(channel_id)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let saved = collect_article(&database, &documents, channel_id, &url, None)
        .await
        .map_err(|error| match error {
            ArticleError::Download => StatusCode::BAD_GATEWAY,
            ArticleError::Storage(error) => internal_error(error),
        })?;
    let (status, id) = match saved {
        SavedArticle::Created(id) => (StatusCode::CREATED, id),
        SavedArticle::Existing(id) => (StatusCode::OK, id),
    };
    Ok((status, Json(ImportedMaterial { id })))
}

#[derive(Serialize)]
pub(super) struct SummaryResponse {
    id: i64,
    article_url: String,
    title: Option<String>,
    event_id: Option<i64>,
    classification_review_required: bool,
    matching_event_ids: Vec<i64>,
}

impl From<MaterialSummary> for SummaryResponse {
    fn from(material: MaterialSummary) -> Self {
        Self {
            id: material.id,
            article_url: material.article_url,
            title: material.title,
            event_id: material.event_id,
            classification_review_required: material.classification_review_required,
            matching_event_ids: material.matching_event_ids,
        }
    }
}

#[derive(Serialize)]
pub(super) struct DetailResponse {
    #[serde(flatten)]
    summary: SummaryResponse,
    body: Option<String>,
    published_at: Option<Timestamp>,
    collected_at: Timestamp,
    feed_urls: Vec<String>,
}

pub(super) async fn list(
    State(database): State<Postgres>,
    Path(channel_id): Path<i32>,
    Query(page): Query<Page>,
) -> Result<Json<Vec<SummaryResponse>>, StatusCode> {
    let (before_id, limit) = page_parameters(page.before_id, page.limit)?;
    let materials = database
        .list_materials(channel_id, page.queue, before_id, limit)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(materials.into_iter().map(SummaryResponse::from).collect()))
}

pub(super) async fn fetch(
    State(database): State<Postgres>,
    Path((channel_id, material_id)): Path<(i32, i64)>,
) -> Result<Json<DetailResponse>, StatusCode> {
    let material = database
        .find_material(channel_id, material_id)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok(Json(DetailResponse {
        summary: material.summary.into(),
        body: material.body,
        published_at: material.published_at,
        collected_at: material.collected_at,
        feed_urls: material.feed_urls,
    }))
}

pub(super) async fn saved_assessment(
    State(database): State<Postgres>,
    Path((channel_id, material_id)): Path<(i32, i64)>,
) -> Result<Json<SavedAssessment>, StatusCode> {
    database
        .saved_assessment(channel_id, material_id)
        .await
        .map_err(internal_error)?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

pub(super) async fn assess(
    State(database): State<Postgres>,
    Extension(models): Extension<ModelClient>,
    Path((channel_id, material_id)): Path<(i32, i64)>,
) -> Result<Json<MaterialAssessment>, StatusCode> {
    assessment::assess_and_save(&database, &models, channel_id, material_id)
        .await
        .map(Json)
        .map_err(|error| match error {
            AssessmentError::MissingMaterial => StatusCode::NOT_FOUND,
            AssessmentError::MissingModel => StatusCode::CONFLICT,
            AssessmentError::Storage(error) => internal_error(error),
            AssessmentError::Model(error) => model_error(error),
        })
}

#[cfg(test)]
mod tests {
    use axum::http::Uri;

    use super::*;

    #[test]
    fn import_accepts_an_article_link_and_keeps_its_citation_fragment() {
        let request = Json::<ImportRequest>::from_bytes(br#"{"article_url":"https://Example.org/story#source"}"#);
        assert_eq!(
            request.unwrap().0.url().unwrap().as_str(),
            "https://example.org/story#source"
        );
        for invalid in [
            br#"{}"#.as_slice(),
            br#"["https://example.org"]"#,
            br#"{"url":"https://example.org"}"#,
        ] {
            assert!(Json::<ImportRequest>::from_bytes(invalid).is_err());
        }
        let request = Json::<ImportRequest>::from_bytes(br#"{"article_url":"file:///story"}"#).unwrap();
        assert_eq!(request.0.url(), Err(StatusCode::UNPROCESSABLE_ENTITY));
    }

    fn parameters(query: &str) -> Result<(Option<i64>, u8), StatusCode> {
        let uri = format!("/materials{query}").parse::<Uri>().unwrap();
        let Query(page) = Query::<Page>::try_from_uri(&uri).map_err(|error| error.status())?;
        page_parameters(page.before_id, page.limit).map(|(before_id, limit)| (before_id, limit.get()))
    }

    #[test]
    fn parses_the_classification_review_queue_with_a_cursor() {
        let uri = "/materials?queue=classification_review&before_id=23&limit=5"
            .parse::<Uri>()
            .unwrap();
        let Query(page) = Query::<Page>::try_from_uri(&uri).unwrap();
        assert_eq!(page.queue, Some(MaterialQueue::ClassificationReview));
        assert_eq!(page.before_id, Some(23));
        assert_eq!(page.limit.unwrap().get(), 5);
        assert_eq!(parameters("?queue=typo"), Err(StatusCode::BAD_REQUEST));
        assert_eq!(
            parameters("?queue=classification_review&queue=classification_review"),
            Err(StatusCode::BAD_REQUEST)
        );
    }

    #[test]
    fn validates_material_page_parameters() {
        assert_eq!(parameters(""), Ok((None, 50)));
        assert_eq!(parameters("?limit=1&before_id=5"), Ok((Some(5), 1)));
        assert_eq!(parameters("?limit=100"), Ok((None, 100)));
        for query in ["?limit=0", "?limit=101", "?limit=no", "?before_id=0", "?before_id=-2"] {
            assert_eq!(parameters(query), Err(StatusCode::BAD_REQUEST), "{query}");
        }
    }
}
