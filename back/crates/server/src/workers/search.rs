use std::time::Duration;

use anyhow::Result;
use izvod_adapters::postgres::Postgres;
use izvod_application::materials::collection::ArticleReader;
use izvod_application::search::collection::search_and_collect;
use izvod_application::search::{SearchError, WebSearch};
use tokio::time::timeout;

pub(super) async fn collect_next(
    database: &Postgres,
    documents: &impl ArticleReader,
    search: &impl WebSearch,
) -> Result<bool> {
    let Some(lease) = database.claim_due_search().await? else {
        return Ok(false);
    };
    let channel_id = lease.channel_id;
    let attempt = search_and_collect(database, documents, search, channel_id, &lease.topic);
    match timeout(Duration::from_secs(360), attempt).await {
        Ok(Ok(report)) => tracing::debug!(
            channel_id,
            inserted = report.inserted,
            skipped = report.skipped,
            failed = report.failed_urls.len(),
            "Scheduled web collection finished"
        ),
        Ok(Err(SearchError::NotConfigured)) => tracing::debug!(channel_id, "Search credential removed"),
        Ok(Err(SearchError::Storage(error) | SearchError::Provider(error))) => {
            tracing::warn!(channel_id, %error, "Scheduled web collection failed");
        }
        Err(_) => tracing::warn!(channel_id, "Scheduled web collection timed out"),
    }
    database.finish_search_attempt(lease).await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU8, NonZeroU32};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use izvod_adapters::postgres::CredentialStore;
    use izvod_application::channels::{ChannelStore, CollectionSource};
    use izvod_application::credentials::CredentialId;
    use izvod_application::materials::MaterialReader;
    use izvod_application::search::SearchResult;
    use izvod_domain::channels::{ChannelSettings, CollectionSchedule};
    use izvod_domain::web_url::WebUrl;

    use super::*;

    #[derive(Default)]
    struct Fixture {
        searches: AtomicUsize,
    }

    impl WebSearch for Fixture {
        async fn search(&self, topic: &str) -> Result<Vec<SearchResult>, SearchError> {
            assert_eq!(topic, "Astronomy");
            self.searches.fetch_add(1, Ordering::Relaxed);
            Ok(vec![SearchResult {
                article_url: WebUrl::parse("https://news.example/space").unwrap(),
                title: "Space".into(),
                description: None,
            }])
        }
    }

    impl ArticleReader for Fixture {
        async fn read_article(&self, _: &WebUrl) -> Result<String> {
            Ok("Downloaded article".into())
        }
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database with the server stopped by make test-integration"]
    async fn scheduled_search_uses_the_channel_topic_once() -> Result<()> {
        let db = Postgres::connect().await?;
        let credentials = CredentialStore::from_env(db.clone())?.unwrap();
        let fixture = Fixture::default();
        let settings = ChannelSettings::new("Web search", "Astronomy")?;
        let id = db.insert_channel(settings).await?.id;
        let hourly = CollectionSchedule {
            interval_minutes: NonZeroU32::new(60),
        };
        db.update_collection_schedule(id, CollectionSource::WebSearch, hourly)
            .await?;
        assert!(!collect_next(&db, &fixture, &fixture).await?);
        credentials
            .save(CredentialId::BraveSearch, "fixture-search-token".into())
            .await?;
        let (first, second) = tokio::try_join!(
            collect_next(&db, &fixture, &fixture),
            collect_next(&db, &fixture, &fixture)
        )?;
        assert_ne!(first, second);
        assert!(!collect_next(&db, &fixture, &fixture).await?);
        assert_eq!(fixture.searches.load(Ordering::Relaxed), 1);
        let page = db.list_materials(id, None, None, NonZeroU8::MIN).await?.unwrap();
        assert_eq!(page[0].article_url, "https://news.example/space");
        credentials.remove(CredentialId::BraveSearch).await?;
        Ok(())
    }
}
