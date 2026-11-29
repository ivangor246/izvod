use std::num::NonZeroU8;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::Postgres;
use izvod_application::assessment::{self, AssessmentError, AssessmentStore, MaterialAssessment, SavedAssessment};
use izvod_application::materials::{MaterialReader, MaterialSummary};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::internal_error;
use crate::http::model_settings::model_error;

#[derive(Deserialize)]
pub(super) struct Page {
    before_id: Option<i64>,
    limit: Option<NonZeroU8>,
}

impl Page {
    fn parameters(self) -> Result<(Option<i64>, NonZeroU8), StatusCode> {
        let limit = self.limit.unwrap_or(NonZeroU8::new(50).unwrap());
        if limit.get() > 100 || self.before_id.is_some_and(|id| id <= 0) {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok((self.before_id, limit))
    }
}

#[derive(Serialize)]
pub(super) struct SummaryResponse {
    id: i64,
    article_url: String,
    title: Option<String>,
    event_id: Option<i64>,
    classification_review_required: bool,
}

impl From<MaterialSummary> for SummaryResponse {
    fn from(material: MaterialSummary) -> Self {
        Self {
            id: material.id,
            article_url: material.article_url,
            title: material.title,
            event_id: material.event_id,
            classification_review_required: material.classification_review_required,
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
    let (before_id, limit) = page.parameters()?;
    let materials = database
        .list_materials(channel_id, before_id, limit)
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

    fn parameters(query: &str) -> Result<(Option<i64>, u8), StatusCode> {
        let uri = format!("/materials{query}").parse::<Uri>().unwrap();
        let Query(page) = Query::<Page>::try_from_uri(&uri).map_err(|error| error.status())?;
        page.parameters().map(|(before_id, limit)| (before_id, limit.get()))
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
