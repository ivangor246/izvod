mod fetch;

use anyhow::{Context, Result};
use feed_rs::{model::Entry, parser};
use izvod_domain::rss::{FeedEntry, FeedUrl};
use izvod_domain::web_url::WebUrl;

pub use crate::documents::DocumentClient as FeedClient;

/// Use the final feed URL as the base for relative article links.
pub fn parse_feed(feed_url: &FeedUrl, document: &[u8]) -> Result<Vec<FeedEntry>> {
    let parser = parser::Builder::new().base_uri(Some(feed_url.as_str())).build();
    let feed = parser.parse(document).context("Could not parse feed document")?;
    Ok(feed.entries.into_iter().filter_map(normalize_entry).collect())
}

fn normalize_entry(entry: Entry) -> Option<FeedEntry> {
    let article_url = entry
        .links
        .iter()
        .filter(|link| link.target.is_none() && matches!(link.rel.as_deref(), None | Some("alternate")))
        .find_map(|link| WebUrl::parse(&link.href))?;
    let title = entry.title.and_then(|text| nonblank(text.content));
    let body = entry
        .content
        .filter(|content| {
            let mime = &content.content_type;
            mime.ty() == "text" || (mime.ty() == "application" && mime.subty() == "xhtml")
        })
        .and_then(|content| content.body)
        .and_then(nonblank)
        .or_else(|| entry.summary.and_then(|text| nonblank(text.content)));
    if title.is_none() && body.is_none() {
        return None;
    }
    Some(FeedEntry {
        article_url,
        title,
        body,
        published_at: entry.published.and_then(|date| date.timestamp().try_into().ok()),
    })
}

fn nonblank(text: String) -> Option<String> {
    (!text.trim().is_empty()).then_some(text)
}
