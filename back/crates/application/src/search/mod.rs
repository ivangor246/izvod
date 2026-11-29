pub mod collection;

use std::future::Future;

use izvod_domain::web_url::WebUrl;

pub struct SearchResult {
    pub article_url: WebUrl,
    pub title: String,
    pub description: Option<String>,
}

pub enum SearchError {
    NotConfigured,
    Storage(anyhow::Error),
    Provider(anyhow::Error),
}

pub trait WebSearch {
    fn search(&self, topic: &str) -> impl Future<Output = Result<Vec<SearchResult>, SearchError>> + Send;
}
