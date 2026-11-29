pub mod collection;

use std::future::Future;
use std::num::NonZeroU8;

use anyhow::Result;
use jiff::Timestamp;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MaterialQueue {
    ClassificationReview,
}

pub struct MaterialSummary {
    pub id: i64,
    pub article_url: String,
    pub title: Option<String>,
    pub event_id: Option<i64>,
    pub classification_review_required: bool,
    pub matching_event_ids: Vec<i64>,
}

pub struct MaterialDetails {
    pub summary: MaterialSummary,
    pub body: Option<String>,
    pub published_at: Option<Timestamp>,
    pub collected_at: Timestamp,
    pub feed_urls: Vec<String>,
}

pub trait MaterialReader {
    fn list_materials(
        &self,
        channel_id: i32,
        queue: Option<MaterialQueue>,
        before_id: Option<i64>,
        limit: NonZeroU8,
    ) -> impl Future<Output = Result<Option<Vec<MaterialSummary>>>> + Send;

    fn find_material(
        &self,
        channel_id: i32,
        material_id: i64,
    ) -> impl Future<Output = Result<Option<MaterialDetails>>> + Send;
}
