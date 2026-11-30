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
fn rss_uses_only_permalink_guids_as_a_fallback_for_the_article_link() {
    let feed = br#"<rss version="2.0" xmlns:x="urn:extension"><channel>
        <x:item><x:guid>https://news.example/foreign</x:guid></x:item>
        <item><guid isPermaLink="false">https://news.example/shared</guid><title>Opaque</title></item>
        <item><guid>https://news.example/shared</guid><title>Default</title></item>
        <item><guid isPermaLink="true">https://news.example/a?x=1&amp;y=2#results</guid>
          <x:guid isPermaLink="false">opaque</x:guid><title>Explicit</title></item>
        <item><guid>https://news.example/id</guid><link>https://news.example/article</link><title>Link</title></item>
        <item><guid>urn:opaque-id</guid><title>Invalid URL</title></item>
        <item><title>Missing GUID</title></item>
        </channel></rss>"#;
    let entries = parse_feed(&feed_url(), feed).unwrap();
    let articles: Vec<_> = entries
        .iter()
        .map(|entry| (entry.title.as_deref().unwrap(), entry.article_url.as_str()))
        .collect();
    assert_eq!(
        articles,
        [
            ("Default", "https://news.example/shared"),
            ("Explicit", "https://news.example/a?x=1&y=2#results"),
            ("Link", "https://news.example/article"),
        ]
    );
}

#[test]
fn rss_permalink_flags_follow_the_feed_encoding() {
    let feed = r#"<?xml version="1.0" encoding="windows-1251"?>
        <rss version="2.0"><channel><item><title>Запуск</title>
        <guid>https://news.example/запуск</guid></item></channel></rss>"#;
    let (encoded, _, errors) = encoding_rs::WINDOWS_1251.encode(feed);
    assert!(!errors);
    let entries = parse_feed(&feed_url(), &encoded).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].title.as_deref(), Some("Запуск"));
    assert_eq!(
        entries[0].article_url.as_str(),
        "https://news.example/%D0%B7%D0%B0%D0%BF%D1%83%D1%81%D0%BA"
    );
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
