mod assessment;
mod classification;
mod preparation;
mod publication;
mod rss;
mod search;

use std::time::Duration;

use anyhow::Result;
use izvod_adapters::brave_search::BraveSearch;
use izvod_adapters::documents::DocumentClient;
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::Postgres;
use izvod_adapters::telegram::Telegram;
use tokio::time::sleep;

pub async fn run(
    database: Postgres,
    documents: DocumentClient,
    search: Option<BraveSearch>,
    models: ModelClient,
    bot: Option<Telegram>,
) {
    let feeds = poll("RSS", || rss::collect_next(&database, &documents));
    let articles = async {
        if let Some(search) = search {
            poll("web search", || search::collect_next(&database, &documents, &search)).await;
        }
    };
    let assessments = poll("assessment", || {
        assessment::assess_next(&database, &models, models.has_credential_store())
    });
    let classifications = poll("classification", || {
        classification::classify_next(&database, &models, models.has_credential_store())
    });
    let preparations = poll("event preparation", || {
        preparation::prepare_next(&database, &models, models.has_credential_store())
    });
    let publications = async {
        if let Some(bot) = bot {
            poll("publication", || publication::publish_next(&database, &bot)).await;
        }
    };
    tokio::join!(
        feeds,
        articles,
        assessments,
        classifications,
        preparations,
        publications
    );
}

async fn poll<F: Future<Output = Result<bool>>>(source: &'static str, next: impl Fn() -> F) {
    loop {
        match next().await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => tracing::warn!(source, %error, "Background worker failed"),
        }
        sleep(Duration::from_secs(5)).await;
    }
}
