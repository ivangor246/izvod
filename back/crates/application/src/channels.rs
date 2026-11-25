use std::future::Future;

use anyhow::Result;
use izvod_domain::channels::{Channel, ChannelSettings};

pub trait ChannelStore {
    fn insert_channel(&self, settings: ChannelSettings) -> impl Future<Output = Result<Channel>> + Send;
    fn list_channels(&self) -> impl Future<Output = Result<Vec<Channel>>> + Send;
}
