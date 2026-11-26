use std::future::Future;

use anyhow::Result;
use izvod_domain::rss::{FeedEntry, FeedUrl};

use super::RssSourceStore;

pub trait FeedReader {
    fn fetch(&self, url: &FeedUrl) -> impl Future<Output = Result<Vec<FeedEntry>>> + Send;
}

pub trait MaterialStore {
    fn save_entries(
        &self,
        channel_id: i32,
        source_id: i32,
        entries: &[FeedEntry],
    ) -> impl Future<Output = Result<Option<u64>>> + Send;
}

pub enum CollectionError {
    SourceNotFound,
    Feed(anyhow::Error),
    Storage(anyhow::Error),
}

pub async fn load_entries(
    store: &impl RssSourceStore,
    reader: &impl FeedReader,
    channel_id: i32,
    source_id: i32,
) -> Result<Vec<FeedEntry>, CollectionError> {
    let url = store
        .source_url(channel_id, source_id)
        .await
        .map_err(CollectionError::Storage)?
        .ok_or(CollectionError::SourceNotFound)?;
    reader.fetch(&url).await.map_err(CollectionError::Feed)
}

pub async fn collect(
    store: &(impl RssSourceStore + MaterialStore),
    reader: &impl FeedReader,
    channel_id: i32,
    source_id: i32,
) -> Result<u64, CollectionError> {
    let entries = load_entries(store, reader, channel_id, source_id).await?;
    store
        .save_entries(channel_id, source_id, &entries)
        .await
        .map_err(CollectionError::Storage)?
        .ok_or(CollectionError::SourceNotFound)
}
