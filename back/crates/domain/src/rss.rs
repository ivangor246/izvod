use std::time::SystemTime;

use crate::web_url::WebUrl;

#[derive(Debug, PartialEq, Eq)]
pub struct FeedUrl(WebUrl);

impl FeedUrl {
    pub fn parse(input: &str) -> Option<Self> {
        let mut url = WebUrl::parse(input)?;
        url.remove_fragment();
        (url.as_str().len() <= 2048).then_some(Self(url))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

pub struct RssSource {
    pub id: i32,
    pub url: FeedUrl,
    pub authoritative: bool,
}

#[derive(Debug)]
pub struct FeedEntry {
    pub article_url: WebUrl,
    pub title: Option<String>,
    pub body: Option<String>,
    pub published_at: Option<SystemTime>,
}

#[cfg(test)]
mod tests {
    use super::FeedUrl;

    #[test]
    fn normalizes_feed_identity_and_keeps_query_parameters() {
        let url = FeedUrl::parse(" HTTPS://Example.org:443/feed?section=news#latest ").unwrap();
        assert_eq!(url.as_str(), "https://example.org/feed?section=news");
    }

    #[test]
    fn requires_an_http_feed_without_credentials() {
        for invalid in [
            "/rss",
            "file:///feed",
            "https://user:pass@example.org/rss",
            "https://a.b/r\nss",
        ] {
            assert!(FeedUrl::parse(invalid).is_none());
        }
        let prefix = "http://example.org/";
        let longest = format!("{prefix}{}", "a".repeat(2048 - prefix.len()));
        assert!(FeedUrl::parse(&longest).is_some());
        assert!(FeedUrl::parse(&format!("{longest}x")).is_none());
    }
}
