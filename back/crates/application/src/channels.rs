use std::future::Future;

use anyhow::Result;
use izvod_domain::channels::{Channel, ChannelSettings};

pub trait ChannelStore {
    fn insert_channel(&self, settings: &ChannelSettings) -> impl Future<Output = Result<i32>> + Send;
    fn list_channels(&self) -> impl Future<Output = Result<Vec<Channel>>> + Send;
}

pub async fn create_channel(store: &impl ChannelStore, settings: ChannelSettings) -> Result<Channel> {
    let id = store.insert_channel(&settings).await?;
    Ok(Channel { id, settings })
}
