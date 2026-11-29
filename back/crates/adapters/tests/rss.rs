use std::time::{Duration, UNIX_EPOCH};

use izvod_adapters::rss::parse_feed;
use izvod_domain::rss::FeedUrl;

fn feed_url() -> FeedUrl {
    FeedUrl::parse("https://news.example/feeds/main.xml").unwrap()
}

#[test]
fn rss_keeps_source_citations_and_prefers_the_full_content() {
    let feed = br#"<rss version="2.0" xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel>
        <item><title>First report</title><comments>https://news.example/discussion</comments>
          <link>https://news.example/report#results</link><description>Short version</description>
          <content:encoded><![CDATA[<p>Full report</p>]]></content:encoded>
          <pubDate>Thu, 01 Jan 1970 02:01:00 +0200</pubDate></item>
        <item><link>https://news.example/second</link><description>A second report</description></item>
        </channel></rss>"#;
    let entries = parse_feed(&feed_url(), feed).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].article_url.as_str(), "https://news.example/report#results");
    assert_eq!(entries[0].title.as_deref(), Some("First report"));
    assert_eq!(entries[0].body.as_deref(), Some("<p>Full report</p>"));
    assert_eq!(entries[0].published_at, Some(UNIX_EPOCH + Duration::from_secs(60)));
    assert!(entries[1].title.is_none());
    assert!(entries[1].published_at.is_none());
    assert_eq!(entries[1].body.as_deref(), Some("A second report"));
}

#[test]
fn atom_resolves_article_links_and_ignores_attachments_and_opaque_ids() {
    let feed = br#"<feed xmlns="http://www.w3.org/2005/Atom">
        <entry><id>urn:entry:1</id><title>Release</title>
          <link rel="enclosure" href="audio.mp3"/><link rel="self" href="entry.xml"/>
          <link href="../release"/><updated>2026-01-01T00:00:00Z</updated>
          <content type="image/png">YXNk</content><summary>Release notes</summary></entry>
        <entry><title>Attachment only</title><link rel="enclosure" href="audio.mp3"/></entry>
        <entry><id>https://news.example/opaque-id</id><title>Missing link</title></entry>
        <entry><title>Invalid citation</title><link href="file:///story"/></entry>
        <entry><link href="empty"/></entry>
        </feed>"#;
    let entries = parse_feed(&feed_url(), feed).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].article_url.as_str(), "https://news.example/release");
    assert_eq!(entries[0].body.as_deref(), Some("Release notes"));
    assert!(entries[0].published_at.is_none());
}

#[test]
fn distinguishes_an_empty_feed_from_an_unrecognized_document() {
    assert!(
        parse_feed(&feed_url(), br#"<rss version="2.0"><channel/></rss>"#)
            .unwrap()
            .is_empty()
    );
    assert!(parse_feed(&feed_url(), b"<html>Not a feed</html>").is_err());
}
