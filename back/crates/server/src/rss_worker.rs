use std::time::Duration;

use anyhow::Result;
use izvod_adapters::postgres::Postgres;
use izvod_adapters::rss::FeedClient;
use izvod_application::rss::collection::{CollectionError, FeedReader, collect};
use tokio::time::{sleep, timeout};

pub async fn run(database: Postgres, feeds: FeedClient) {
    loop {
        match collect_next(&database, &feeds).await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "RSS scheduling failed"),
        }
        sleep(Duration::from_secs(5)).await;
    }
}

async fn collect_next(database: &Postgres, feeds: &impl FeedReader) -> Result<bool> {
    let Some(lease) = database.claim_due_feed().await? else {
        return Ok(false);
    };
    let (channel_id, source_id) = (lease.channel_id, lease.source_id);
    let attempt = collect(database, feeds, channel_id, source_id);
    match timeout(Duration::from_secs(45), attempt).await {
        Ok(Ok(inserted)) => tracing::debug!(channel_id, source_id, inserted, "Scheduled RSS collection finished"),
        Ok(Err(CollectionError::SourceNotFound)) => {}
        Ok(Err(CollectionError::Feed(error))) => tracing::warn!(channel_id, source_id, %error, "RSS feed failed"),
        Ok(Err(CollectionError::Storage(error))) => return Err(error),
        Err(_) => tracing::warn!(channel_id, source_id, "Scheduled RSS collection timed out"),
    }
    database.finish_feed_attempt(lease).await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU8, NonZeroU32};

    use izvod_application::channels::ChannelStore;
    use izvod_application::materials::MaterialReader;
    use izvod_application::rss::{AddSourceResult, RssSourceStore};
    use izvod_domain::channels::{ChannelSettings, CollectionSchedule};
    use izvod_domain::rss::{FeedEntry, FeedUrl};
    use izvod_domain::web_url::WebUrl;

    use super::*;

    struct FixtureFeed;

    impl FeedReader for FixtureFeed {
        async fn fetch(&self, _: &FeedUrl) -> Result<Vec<FeedEntry>> {
            Ok(vec![FeedEntry {
                article_url: WebUrl::parse("https://news.example/story").unwrap(),
                title: Some("Scheduled story".into()),
                body: None,
                published_at: None,
            }])
        }
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database with the server stopped by make test-integration"]
    async fn scheduled_workers_collect_a_due_subscription_once() -> Result<()> {
        let db = Postgres::connect().await?;
        let id = db.insert_channel(ChannelSettings::new("Scheduled", "News")?).await?.id;
        let source = db.add_source(id, FeedUrl::parse("https://news.example/rss").unwrap()).await?;
        assert!(matches!(source, AddSourceResult::Added(_)));
        assert!(!collect_next(&db, &FixtureFeed).await?);

        let schedule = CollectionSchedule {
            interval_minutes: NonZeroU32::new(60),
        };
        db.update_collection_schedule(id, schedule).await?;
        let (first, second) = tokio::try_join!(collect_next(&db, &FixtureFeed), collect_next(&db, &FixtureFeed))?;
        assert_ne!(first, second);
        assert!(!collect_next(&db, &FixtureFeed).await?);
        let page = db.list_materials(id, None, NonZeroU8::MIN).await?.unwrap();
        assert_eq!(page[0].article_url, "https://news.example/story");
        Ok(())
    }
}
