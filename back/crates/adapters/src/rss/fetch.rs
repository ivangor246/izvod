use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use izvod_application::rss::collection::FeedReader;
use izvod_domain::rss::{FeedEntry, FeedUrl};
use reqwest::{Client, Url, redirect};
use reqwest_ssrf_guard::Acl;

use super::parse_feed;

const MAX_FEED_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone)]
pub struct FeedClient {
    client: Client,
    acl: Acl,
}

impl FeedClient {
    pub fn new() -> Result<Self> {
        let acl = Acl::new().deny_local_network().deny_ip_when(|ip| match ip {
            IpAddr::V4(ip) => ip.octets()[0] >= 224 || ip.is_documentation(),
            IpAddr::V6(ip) => ip.segments()[0] & 0xe000 != 0x2000,
        });
        Self::with_acl(acl)
    }

    fn with_acl(acl: Acl) -> Result<Self> {
        let guarded_redirect = acl.redirect_policy();
        let client = Client::builder()
            .no_proxy()
            .referer(false)
            .dns_resolver(Arc::new(acl.clone()))
            .redirect(redirect::Policy::custom(move |attempt| {
                if FeedUrl::parse(attempt.url().as_str()).is_none() {
                    return attempt.error("Invalid feed redirect URL");
                }
                guarded_redirect.redirect(attempt)
            }))
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("Izvod/", env!("CARGO_PKG_VERSION")))
            .build()
            .context("Could not initialize the feed client")?;
        Ok(Self { client, acl })
    }

    pub async fn fetch(&self, url: &FeedUrl) -> Result<Vec<FeedEntry>> {
        let url = Url::parse(url.as_str())?;
        self.acl.validate_url(&url).context("Feed destination is blocked")?;
        let mut response = self.client.get(url).send().await.context("Could not retrieve feed")?;
        ensure!(response.status().is_success(), "Feed returned HTTP {}", response.status());
        let final_url = FeedUrl::parse(response.url().as_str()).context("Invalid final feed URL")?;
        if let Some(length) = response.content_length() {
            ensure!(length <= MAX_FEED_BYTES as u64, "Feed exceeds size limit");
        }
        let mut document = Vec::new();
        while let Some(chunk) = response.chunk().await.context("Could not read feed")? {
            ensure!(chunk.len() <= MAX_FEED_BYTES - document.len(), "Feed exceeds size limit");
            document.extend_from_slice(&chunk);
        }
        tokio::task::spawn_blocking(move || parse_feed(&final_url, &document))
            .await
            .context("Feed parser task failed")?
    }
}

impl FeedReader for FeedClient {
    async fn fetch(&self, url: &FeedUrl) -> Result<Vec<FeedEntry>> {
        FeedClient::fetch(self, url).await
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    use super::*;

    async fn fixture(responses: Vec<String>) -> FeedUrl {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for response in responses {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut lines = BufReader::new(&mut stream).lines();
                while let Some(line) = lines.next_line().await.unwrap() {
                    if line.is_empty() {
                        break;
                    }
                }
                let _ = stream.write_all(response.as_bytes()).await;
            }
        });
        FeedUrl::parse(&format!("http://{addr}/start")).unwrap()
    }

    fn fixture_client() -> FeedClient {
        FeedClient::with_acl(Acl::new().default_deny().allow_ip_when(|ip| ip.is_loopback())).unwrap()
    }

    #[tokio::test]
    async fn parses_the_response_using_the_redirect_destination() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <entry><title>Report</title><link href="report"/></entry></feed>"#;
        let url = fixture(vec![
            "HTTP/1.1 302 Found\r\nConnection: close\r\nLocation: /news/feed.xml\r\n\r\n".into(),
            format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{xml}"),
        ])
        .await;
        let entries = fixture_client().fetch(&url).await.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].article_url.as_str(), url.as_str().replace("/start", "/news/report"));
    }

    #[tokio::test]
    async fn enforces_the_body_limit_without_content_length() {
        let response = format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{}", "x".repeat(MAX_FEED_BYTES + 1));
        let url = fixture(vec![response]).await;
        let error = fixture_client().fetch(&url).await.unwrap_err();
        assert_eq!(error.to_string(), "Feed exceeds size limit");
    }

    #[tokio::test]
    async fn rejects_local_feed_addresses_before_connecting() {
        let url = FeedUrl::parse("http://127.0.0.1/feed").unwrap();
        let error = FeedClient::new().unwrap().fetch(&url).await.unwrap_err();
        assert_eq!(error.to_string(), "Feed destination is blocked");
    }
}
