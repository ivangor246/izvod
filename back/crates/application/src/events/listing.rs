use std::future::Future;
use std::num::NonZeroU8;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::drafts::ReviewStatus;
use crate::delivery::Delivery;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EventQueue {
    Review,
    Unconfirmed,
}

#[derive(Debug, Serialize)]
pub struct EventSummary {
    pub id: i64,
    pub title: String,
    pub material_count: i64,
    pub draft: Option<DraftSummary>,
    pub delivery: Option<Delivery>,
}

#[derive(Debug, Serialize)]
pub struct DraftSummary {
    pub version: i64,
    pub review_status: ReviewStatus,
}

pub trait EventReader {
    fn list_events(
        &self,
        channel: i32,
        queue: Option<EventQueue>,
        before_id: Option<i64>,
        limit: NonZeroU8,
    ) -> impl Future<Output = Result<Option<Vec<EventSummary>>>> + Send;
}
