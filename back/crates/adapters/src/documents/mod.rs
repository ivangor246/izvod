use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use encoding_rs::{Encoding, UTF_8};
use izvod_application::materials::collection::ArticleReader;
use izvod_domain::rss::FeedUrl;
use izvod_domain::web_url::WebUrl;
use reqwest::{Client, Response, Url, redirect};
use reqwest_ssrf_guard::Acl;

const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone)]
pub struct DocumentClient {
    client: Client,
    acl: Acl,
}

impl DocumentClient {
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
                    return attempt.error("Invalid document redirect URL");
                }
                guarded_redirect.redirect(attempt)
            }))
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("Izvod/", env!("CARGO_PKG_VERSION")))
            .build()
            .context("Could not initialize the document client")?;
        Ok(Self { client, acl })
    }

    pub(crate) async fn get(&self, address: &str) -> Result<Response> {
        let url = Url::parse(address)?;
        self.acl.validate_url(&url).context("Document destination is blocked")?;
        let response = self
            .client
            .get(url)
            .send()
            .await
            .context("Could not retrieve document")?;
        ensure!(
            response.status().is_success(),
            "Document returned HTTP {}",
            response.status()
        );
        Ok(response)
    }
}

pub(crate) async fn read_body(mut response: Response) -> Result<Vec<u8>> {
    if let Some(length) = response.content_length() {
        ensure!(length <= MAX_DOCUMENT_BYTES as u64, "Document exceeds size limit");
    }
    let mut document = Vec::new();
    while let Some(chunk) = response.chunk().await.context("Could not read document")? {
        ensure!(
            chunk.len() <= MAX_DOCUMENT_BYTES - document.len(),
            "Document exceeds size limit"
        );
        document.extend_from_slice(&chunk);
    }
    Ok(document)
}

impl ArticleReader for DocumentClient {
    async fn read_article(&self, url: &WebUrl) -> Result<String> {
        let response = self.get(url.as_str()).await?;
        let content_type: mime::Mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .context("Missing article media type")?
            .to_str()?
            .parse()?;
        ensure!(
            matches!(
                content_type.essence_str(),
                "text/html" | "application/xhtml+xml" | "text/plain"
            ),
            "Unsupported article media type"
        );
        let encoding = match content_type.get_param(mime::CHARSET) {
            Some(label) => Encoding::for_label(label.as_str().as_bytes()).context("Unknown article encoding")?,
            None => UTF_8,
        };
        let bytes = read_body(response).await?;
        let (body, _, errors) = encoding.decode(&bytes);
        ensure!(!errors && !body.trim().is_empty(), "Invalid or empty article text");
        Ok(body.into_owned())
    }
}

#[cfg(test)]
mod tests;
