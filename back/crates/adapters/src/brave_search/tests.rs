use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::*;

async fn fixture(status: &str, body: &str) -> (String, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/search", listener.local_addr().unwrap());
    let response = format!("HTTP/1.1 {status}\r\nConnection: close\r\n\r\n{body}");
    let request = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut lines = BufReader::new(&mut socket).lines();
        let mut headers = Vec::new();
        while let Some(line) = lines.next_line().await.unwrap() {
            if line.is_empty() {
                break;
            }
            headers.push(line);
        }
        let _ = socket.write_all(response.as_bytes()).await;
        headers
    });
    (endpoint, request)
}

#[test]
fn fits_unicode_topics_to_query_limits() {
    let words = vec!["word"; 80].join(" ");
    assert_eq!(query_from_topic(&words).split_whitespace().count(), 75);
    let word = "я".repeat(600);
    assert_eq!(query_from_topic(&format!("{word}я")), word);
    assert_eq!(query_from_topic(&format!("{word} more")), word);
    assert_eq!(query_from_topic(&format!("first {word}")), "first");
    assert_eq!(query_from_topic("две\n темы"), "две темы");
}

#[tokio::test]
async fn sends_the_token_in_a_header_and_preserves_web_ranking() -> Result<()> {
    let body = r#"{"type":"search","web":{"results":[
        {"url":"https://EXAMPLE.org/a#cite","title":"One","description":"Report"},
        {"url":"file:///invalid","title":"Skip"},
        {"url":"https://example.org/b","title":"Two"}]}}"#;
    let (endpoint, request) = fixture("200 OK", body).await;
    let client = BraveSearch::new(None)?;
    let hits = client.request(&endpoint, "наука & Rust", b"fixture-secret").await?;
    let headers = request.await?;
    let target = headers[0].split_whitespace().nth(1).unwrap();
    let url = Url::parse(&endpoint)?.join(target)?;
    assert!(
        url.query_pairs()
            .any(|(key, value)| key == "q" && value == "наука & Rust")
    );
    assert!(!target.contains("fixture-secret"));
    assert!(
        headers
            .iter()
            .any(|h| h.eq_ignore_ascii_case("x-subscription-token: fixture-secret"))
    );
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].article_url.as_str(), "https://example.org/a#cite");
    assert_eq!(hits[0].description.as_deref(), Some("Report"));
    assert_eq!(hits[1].title, "Two");
    assert!(hits[1].description.is_none());
    Ok(())
}

#[tokio::test]
async fn separates_empty_results_from_provider_errors() -> Result<()> {
    let client = BraveSearch::new(None)?;
    let (endpoint, _) = fixture("200 OK", r#"{"type":"search"}"#).await;
    assert!(client.request(&endpoint, "topic", b"key").await?.is_empty());
    for (status, body) in [
        ("200 OK", "{}"),
        ("200 OK", "invalid"),
        ("429 Too Many Requests", "{}"),
        ("302 Found\r\nLocation: /elsewhere", "{}"),
    ] {
        let (endpoint, _) = fixture(status, body).await;
        let error = client.request(&endpoint, "topic", b"key").await.err().unwrap();
        if status.starts_with("302") {
            assert!(error.to_string().contains("302"));
        }
    }
    let (endpoint, _) = fixture("200 OK", &"x".repeat(MAX_RESPONSE_BYTES + 1)).await;
    let error = client.request(&endpoint, "topic", b"key").await.err().unwrap();
    assert_eq!(error.to_string(), "Brave Search response too large");
    assert!(matches!(client.search("topic").await, Err(SearchError::NotConfigured)));
    Ok(())
}
