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

#[derive(Clone, Copy)]
struct ModelJob {
    has_credentials: bool,
    deadline: Duration,
}

impl ModelJob {
    fn new(has_credentials: bool, inference_timeout: Duration) -> Self {
        Self {
            has_credentials,
            deadline: inference_timeout + Duration::from_secs(30),
        }
    }

    fn lease(self) -> Duration {
        self.deadline + Duration::from_secs(30)
    }
}

#[cfg(test)]
const TEST_JOB: ModelJob = ModelJob {
    has_credentials: false,
    deadline: Duration::from_secs(90),
};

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
    let job = ModelJob::new(models.has_credential_store(), models.timeout());
    let assessments = poll("assessment", || assessment::assess_next(&database, &models, job));
    let classifications = poll("classification", || {
        classification::classify_next(&database, &models, job)
    });
    let preparations = poll("event preparation", || {
        preparation::prepare_next(&database, &models, job)
    });
    let publications = async {
        if let Some(bot) = bot {
            tokio::join!(
                poll("publication schedule", || database.queue_publication_slot()),
                poll("Telegram delivery", || publication::publish_next(&database, &bot))
            );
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
