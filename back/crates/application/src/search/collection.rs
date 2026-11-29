use std::collections::HashSet;
use std::future::Future;

use anyhow::Result;
use izvod_domain::web_url::WebUrl;

use super::{SearchError, SearchResult, WebSearch};

pub trait ArticleReader {
    fn read_article(&self, url: &WebUrl) -> impl Future<Output = Result<String>> + Send;
}

pub trait ArticleStore {
    fn has_article(&self, channel_id: i32, url: &WebUrl) -> impl Future<Output = Result<bool>> + Send;
    fn insert_article(
        &self,
        channel_id: i32,
        hit: &SearchResult,
        body: String,
    ) -> impl Future<Output = Result<bool>> + Send;
}

#[derive(Default)]
pub struct CollectionReport {
    pub inserted: usize,
    pub skipped: usize,
    pub failed_urls: Vec<String>,
}

pub async fn search_and_collect(
    store: &impl ArticleStore,
    reader: &impl ArticleReader,
    search: &impl WebSearch,
    channel_id: i32,
    topic: &str,
) -> Result<CollectionReport, SearchError> {
    let results = search.search(topic).await?;
    collect(store, reader, channel_id, &results).await.map_err(SearchError::Storage)
}

pub async fn collect(
    store: &impl ArticleStore,
    reader: &impl ArticleReader,
    channel_id: i32,
    results: &[SearchResult],
) -> Result<CollectionReport> {
    let mut report = CollectionReport::default();
    let mut seen = HashSet::new();
    for hit in results {
        let url = &hit.article_url;
        if !seen.insert(url.as_str()) || store.has_article(channel_id, url).await? {
            report.skipped += 1;
            continue;
        }
        let Ok(body) = reader.read_article(url).await else {
            report.failed_urls.push(url.as_str().to_owned());
            continue;
        };
        if store.insert_article(channel_id, hit, body).await? {
            report.inserted += 1;
        } else {
            report.skipped += 1;
        }
    }
    Ok(report)
}
