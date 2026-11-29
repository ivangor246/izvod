mod rss;
mod search;

use std::time::Duration;

use anyhow::Result;
use izvod_adapters::brave_search::BraveSearch;
use izvod_adapters::documents::DocumentClient;
use izvod_adapters::postgres::Postgres;
use tokio::time::sleep;

pub async fn run(database: Postgres, documents: DocumentClient, search: Option<BraveSearch>) {
    let feeds = poll("RSS", || rss::collect_next(&database, &documents));
    let articles = async {
        if let Some(search) = search {
            poll("web search", || search::collect_next(&database, &documents, &search)).await;
        }
    };
    tokio::join!(feeds, articles);
}

async fn poll<F: Future<Output = Result<bool>>>(source: &'static str, next: impl Fn() -> F) {
    loop {
        match next().await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => tracing::warn!(source, %error, "Collection scheduling failed"),
        }
        sleep(Duration::from_secs(5)).await;
    }
}
