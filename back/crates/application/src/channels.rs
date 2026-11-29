use std::future::Future;

use anyhow::Result;
use izvod_domain::channels::{Channel, ChannelSettings, CollectionSchedule};
use izvod_domain::evidence::EvidencePolicy;
use izvod_domain::publication_settings::{PostFormat, PublicationSettings};

#[derive(Clone, Copy)]
pub enum CollectionSource {
    Rss,
    WebSearch,
}

pub trait ChannelStore {
    fn collection_schedule(
        &self,
        id: i32,
        source: CollectionSource,
    ) -> impl Future<Output = Result<Option<CollectionSchedule>>> + Send;
    fn update_collection_schedule(
        &self,
        id: i32,
        source: CollectionSource,
        schedule: CollectionSchedule,
    ) -> impl Future<Output = Result<Option<CollectionSchedule>>> + Send;
    fn evidence_policy(&self, id: i32) -> impl Future<Output = Result<Option<EvidencePolicy>>> + Send;
    fn update_evidence_policy(
        &self,
        id: i32,
        policy: EvidencePolicy,
    ) -> impl Future<Output = Result<Option<EvidencePolicy>>> + Send;
    fn insert_channel(&self, settings: ChannelSettings) -> impl Future<Output = Result<Channel>> + Send;
    fn list_channels(&self) -> impl Future<Output = Result<Vec<Channel>>> + Send;
    fn find_channel(&self, id: i32) -> impl Future<Output = Result<Option<Channel>>> + Send;
    fn update_channel(
        &self,
        id: i32,
        settings: ChannelSettings,
    ) -> impl Future<Output = Result<Option<Channel>>> + Send;
    fn publication_settings(&self, id: i32) -> impl Future<Output = Result<Option<PublicationSettings>>> + Send;
    fn update_publication_settings(
        &self,
        id: i32,
        format: PostFormat,
        auto_publish: Option<bool>,
    ) -> impl Future<Output = Result<Option<PublicationSettings>>> + Send;
}
