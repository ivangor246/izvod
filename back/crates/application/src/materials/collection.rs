use std::future::Future;

use anyhow::Result;
use izvod_domain::web_url::WebUrl;

pub trait ArticleReader {
    fn read_article(&self, url: &WebUrl) -> impl Future<Output = Result<String>> + Send;
}

pub trait ArticleStore {
    fn article_id(&self, channel: i32, url: &WebUrl) -> impl Future<Output = Result<Option<i64>>> + Send;

    fn insert_article(
        &self,
        channel: i32,
        url: &WebUrl,
        title: Option<&str>,
        body: String,
    ) -> impl Future<Output = Result<SavedArticle>> + Send;
}

#[derive(Debug, PartialEq, Eq)]
pub enum SavedArticle {
    Created(i64),
    Existing(i64),
}

#[derive(Debug)]
pub enum ArticleError {
    Download,
    Storage(anyhow::Error),
}

pub async fn collect_article(
    store: &impl ArticleStore,
    reader: &impl ArticleReader,
    channel: i32,
    url: &WebUrl,
    title: Option<&str>,
) -> Result<SavedArticle, ArticleError> {
    if let Some(id) = store.article_id(channel, url).await.map_err(ArticleError::Storage)? {
        return Ok(SavedArticle::Existing(id));
    }
    let body = reader.read_article(url).await.map_err(|_| ArticleError::Download)?;
    store
        .insert_article(channel, url, title, body)
        .await
        .map_err(ArticleError::Storage)
}
