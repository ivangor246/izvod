use std::collections::HashSet;

use anyhow::Result;

use super::{SearchError, SearchResult, WebSearch};
use crate::materials::collection::{ArticleError, ArticleReader, ArticleStore, SavedArticle, collect_article};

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
    collect(store, reader, channel_id, &results)
        .await
        .map_err(SearchError::Storage)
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
        if !seen.insert(url.as_str()) {
            report.skipped += 1;
            continue;
        }
        match collect_article(store, reader, channel_id, url, Some(&hit.title)).await {
            Ok(SavedArticle::Created(_)) => report.inserted += 1,
            Ok(SavedArticle::Existing(_)) => report.skipped += 1,
            Err(ArticleError::Download) => report.failed_urls.push(url.as_str().to_owned()),
            Err(ArticleError::Storage(error)) => return Err(error),
        }
    }
    Ok(report)
}
