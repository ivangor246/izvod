use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use izvod_application::credentials::CredentialId;
use izvod_application::search::{SearchError, SearchResult, WebSearch};
use izvod_domain::web_url::WebUrl;
use reqwest::header::{ACCEPT, HeaderValue};
use reqwest::{Client, Url, redirect};
use serde::Deserialize;

use crate::postgres::CredentialStore;

const ENDPOINT: &str = "https://api.search.brave.com/res/v1/web/search";
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Clone)]
pub struct BraveSearch {
    client: Client,
    credentials: Option<Arc<CredentialStore>>,
}

impl BraveSearch {
    pub fn new(credentials: Option<Arc<CredentialStore>>) -> Result<Self> {
        let client = Client::builder()
            .redirect(redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .no_proxy()
            .build()
            .context("Could not initialize Brave Search")?;
        Ok(Self { client, credentials })
    }

    async fn request(&self, endpoint: &str, topic: &str, key: &[u8]) -> Result<Vec<SearchResult>> {
        let mut url = Url::parse(endpoint)?;
        url.query_pairs_mut()
            .append_pair("q", &query_from_topic(topic))
            .append_pair("result_filter", "web")
            .append_pair("text_decorations", "false");
        let mut token = HeaderValue::from_bytes(key).context("Invalid Brave Search credential")?;
        token.set_sensitive(true);
        let mut response = self
            .client
            .get(url)
            .header("X-Subscription-Token", token)
            .header(ACCEPT, "application/json")
            .send()
            .await
            .context("Could not reach Brave Search")?;
        ensure!(
            response.status().is_success(),
            "Brave Search returned HTTP {}",
            response.status()
        );
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.context("Could not read Brave Search response")? {
            ensure!(
                chunk.len() <= MAX_RESPONSE_BYTES - body.len(),
                "Brave Search response too large"
            );
            body.extend_from_slice(&chunk);
        }
        let SearchResponse::Search { web } = serde_json::from_slice(&body).context("Invalid Brave Search response")?;
        let Some(web) = web else {
            return Ok(Vec::new());
        };
        Ok(web
            .results
            .into_iter()
            .take(20)
            .filter_map(WebResult::into_result)
            .collect())
    }
}

impl WebSearch for BraveSearch {
    async fn search(&self, topic: &str) -> Result<Vec<SearchResult>, SearchError> {
        let store = self.credentials.as_ref().ok_or(SearchError::NotConfigured)?;
        let key = store
            .load(CredentialId::BraveSearch)
            .await
            .map_err(SearchError::Storage)?
            .ok_or(SearchError::NotConfigured)?;
        self.request(ENDPOINT, topic, &key).await.map_err(SearchError::Provider)
    }
}

fn query_from_topic(topic: &str) -> String {
    let words: Vec<_> = topic.split_whitespace().take(75).collect();
    let query = words.join(" ");
    let Some((end, next)) = query.char_indices().nth(600) else {
        return query;
    };
    let prefix = &query[..end];
    if next == ' ' {
        return prefix.to_owned();
    }
    prefix.rsplit_once(' ').map_or(prefix, |(whole, _)| whole).to_owned()
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum SearchResponse {
    Search { web: Option<WebResults> },
}

#[derive(Deserialize)]
struct WebResults {
    results: Vec<WebResult>,
}

#[derive(Deserialize)]
struct WebResult {
    url: String,
    title: String,
    description: Option<String>,
}

impl WebResult {
    fn into_result(self) -> Option<SearchResult> {
        Some(SearchResult {
            article_url: WebUrl::parse(&self.url)?,
            title: self.title,
            description: self.description,
        })
    }
}

#[cfg(test)]
mod tests;
