use izvod_domain::rss::FeedUrl;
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

fn fixture_client() -> DocumentClient {
    DocumentClient::with_acl(Acl::new().default_deny().allow_ip_when(|ip| ip.is_loopback())).unwrap()
}

#[tokio::test]
async fn parses_the_response_using_the_redirect_destination() {
    let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
        <entry><title>Report</title><link href="report"/></entry></feed>"#;
    let location = format!("/news/feed.xml?signature={}", "a".repeat(2100));
    let url = fixture(vec![
        format!("HTTP/1.1 302 Found\r\nConnection: close\r\nLocation: {location}\r\n\r\n"),
        format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{xml}"),
    ])
    .await;
    let entries = fixture_client().fetch(&url).await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].article_url.as_str(),
        url.as_str().replace("/start", "/news/report")
    );
}

#[tokio::test]
async fn article_redirects_can_exceed_the_subscription_url_limit() {
    let location = format!("/report?signature={}", "a".repeat(2100));
    let url = fixture(vec![
        format!("HTTP/1.1 302 Found\r\nConnection: close\r\nLocation: {location}\r\n\r\n"),
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nReport".into(),
    ])
    .await;
    let article = WebUrl::parse(url.as_str()).unwrap();
    assert_eq!(fixture_client().read_article(&article).await.unwrap(), "Report");
}

#[tokio::test]
async fn enforces_the_body_limit_without_content_length() {
    let body = "x".repeat(MAX_DOCUMENT_BYTES + 1);
    let response = format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{body}");
    let url = fixture(vec![response]).await;
    let error = fixture_client().fetch(&url).await.unwrap_err();
    assert_eq!(error.to_string(), "Document exceeds size limit");
}

#[tokio::test]
async fn reads_article_pages_and_rejects_binary_responses() {
    for (mime, expected) in [
        ("text/html; charset=utf-8", Some("<p>News</p>")),
        ("application/pdf", None),
    ] {
        let response = format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nConnection: close\r\n\r\n<p>News</p>");
        let url = fixture(vec![response]).await;
        let article = WebUrl::parse(url.as_str()).unwrap();
        assert_eq!(fixture_client().read_article(&article).await.ok().as_deref(), expected);
    }
    let local = WebUrl::parse("http://127.0.0.1/story").unwrap();
    assert!(DocumentClient::new().unwrap().read_article(&local).await.is_err());
}

#[tokio::test]
async fn rejects_local_feed_addresses_before_connecting() {
    let url = FeedUrl::parse("http://127.0.0.1/feed").unwrap();
    let error = DocumentClient::new().unwrap().fetch(&url).await.unwrap_err();
    assert_eq!(error.to_string(), "Document destination is blocked");
}
