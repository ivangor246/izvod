use anyhow::{Context, Result};
use izvod_application::rss::collection::FeedReader;
use izvod_domain::rss::{FeedEntry, FeedUrl};

use super::parse_feed;
use crate::documents::{DocumentClient, read_body};

impl DocumentClient {
    pub async fn fetch(&self, url: &FeedUrl) -> Result<Vec<FeedEntry>> {
        let response = self.get(url.as_str()).await?;
        let final_url = FeedUrl::parse(response.url().as_str()).context("Invalid final feed URL")?;
        let document = read_body(response).await?;
        tokio::task::spawn_blocking(move || parse_feed(&final_url, &document))
            .await
            .context("Feed parser task failed")?
    }
}

impl FeedReader for DocumentClient {
    async fn fetch(&self, url: &FeedUrl) -> Result<Vec<FeedEntry>> {
        DocumentClient::fetch(self, url).await
    }
}
