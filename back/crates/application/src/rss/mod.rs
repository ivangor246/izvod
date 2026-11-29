pub mod collection;

use std::future::Future;

use anyhow::Result;
use izvod_domain::rss::{FeedUrl, RssSource};

pub enum AddSourceResult {
    Added(RssSource),
    AlreadySubscribed,
    ChannelNotFound,
}

pub trait RssSourceStore {
    fn source_url(&self, channel_id: i32, source_id: i32) -> impl Future<Output = Result<Option<FeedUrl>>> + Send;
    fn add_source(
        &self,
        channel_id: i32,
        url: FeedUrl,
        authoritative: bool,
    ) -> impl Future<Output = Result<AddSourceResult>> + Send;
    fn list_sources(&self, channel_id: i32) -> impl Future<Output = Result<Option<Vec<RssSource>>>> + Send;
    fn set_authority(
        &self,
        channel_id: i32,
        source_id: i32,
        authoritative: bool,
    ) -> impl Future<Output = Result<Option<RssSource>>> + Send;
    fn remove_source(&self, channel_id: i32, source_id: i32) -> impl Future<Output = Result<bool>> + Send;
}
