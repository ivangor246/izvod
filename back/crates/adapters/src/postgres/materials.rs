use anyhow::{Context, Result};
use izvod_application::rss::collection::MaterialStore;
use izvod_domain::rss::FeedEntry;
use jiff::Timestamp;

use super::Postgres;

impl MaterialStore for Postgres {
    async fn save_entries(&self, channel_id: i32, source_id: i32, entries: &[FeedEntry]) -> Result<Option<u64>> {
        let mut urls = Vec::with_capacity(entries.len());
        let mut titles = Vec::with_capacity(entries.len());
        let mut bodies = Vec::with_capacity(entries.len());
        let mut dates = Vec::with_capacity(entries.len());
        for entry in entries {
            urls.push(entry.article_url.as_str());
            titles.push(entry.title.as_ref().map(|text| text.replace('\0', "�")));
            bodies.push(entry.body.as_ref().map(|text| text.replace('\0', "�")));
            let date = entry.published_at.map(Timestamp::try_from).transpose()?;
            dates.push(date.map(|ts| ts.to_string()));
        }

        let mut tx = self.pool.begin().await?;
        // The download ran outside this transaction. Keep the subscription until the batch commits.
        let feed_url = sqlx::query_scalar::<_, String>(
            "SELECT url FROM izvod.rss_sources WHERE channel_id = $1 AND id = $2 FOR KEY SHARE",
        )
        .bind(channel_id)
        .bind(source_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(feed_url) = feed_url else {
            return Ok(None);
        };

        let inserted = sqlx::query(
            "INSERT INTO izvod.materials (channel_id, article_url, url_digest, title, body, published_at)
             SELECT $1, url, sha256(convert_to(url, 'UTF8')), title, body, published::timestamptz
             FROM unnest($2::text[], $3::text[], $4::text[], $5::text[])
                  WITH ORDINALITY AS entries(url, title, body, published, position)
             ORDER BY url COLLATE \"C\", position
             ON CONFLICT (channel_id, url_digest) DO NOTHING",
        )
        .bind(channel_id)
        .bind(&urls)
        .bind(titles)
        .bind(bodies)
        .bind(dates)
        .execute(&mut *tx)
        .await
        .context("Could not save collected materials")?
        .rows_affected();

        sqlx::query(
            "INSERT INTO izvod.material_feeds (material_id, feed_url)
             SELECT m.id, $3 FROM (SELECT DISTINCT unnest($2::text[]) AS url) AS entries
             JOIN izvod.materials m ON m.channel_id = $1 AND m.url_digest = sha256(convert_to(entries.url, 'UTF8'))
             ORDER BY m.id ON CONFLICT DO NOTHING",
        )
        .bind(channel_id)
        .bind(&urls)
        .bind(feed_url)
        .execute(&mut *tx)
        .await
        .context("Could not record material sources")?;
        tx.commit().await?;
        Ok(Some(inserted))
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::channels::ChannelStore;
    use izvod_application::rss::{AddSourceResult, RssSourceStore};
    use izvod_domain::channels::ChannelSettings;
    use izvod_domain::rss::FeedUrl;

    use super::*;
    use crate::rss::parse_feed;

    async fn subscribe(db: &Postgres, channel: i32, url: &str) -> Result<i32> {
        match db.add_source(channel, FeedUrl::parse(url).unwrap()).await? {
            AddSourceResult::Added(source) => Ok(source.id),
            _ => anyhow::bail!("Expected a new subscription"),
        }
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn collection_preserves_materials_and_feed_provenance() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("Feeds", "News")?).await?.id;
        let other = db.insert_channel(ChannelSettings::new("Other", "News")?).await?.id;
        let url = "https://news.example/feed";
        let first = subscribe(&db, channel, url).await?;
        let second = subscribe(&db, channel, "https://news.example/other").await?;
        let third = subscribe(&db, other, url).await?;
        let xml = br#"<rss version="2.0"><channel>
            <item><link>https://news.example/story#citation</link><title>First</title>
            <description>Original</description><pubDate>Thu, 01 Jan 1970 00:00:00 GMT</pubDate></item>
            <item><link>https://news.example/story#citation</link><title>Repeat</title></item>
            </channel></rss>"#;
        let entries = parse_feed(&FeedUrl::parse(url).unwrap(), xml)?;

        let (a, b) = tokio::try_join!(
            db.save_entries(channel, first, &entries),
            db.save_entries(channel, second, &entries)
        )?;
        assert_eq!(a.unwrap() + b.unwrap(), 1);
        assert_eq!(db.save_entries(channel, first, &entries).await?, Some(0));
        assert_eq!(db.save_entries(other, third, &entries).await?, Some(1));
        assert_eq!(db.save_entries(channel, third, &entries).await?, None);
        assert!(db.remove_source(channel, first).await?);
        assert_eq!(db.save_entries(channel, first, &entries).await?, None);
        let sources: Vec<String> = sqlx::query_scalar(
            "SELECT f.feed_url FROM izvod.material_feeds f JOIN izvod.materials m ON m.id = f.material_id
             WHERE m.channel_id = $1 AND m.article_url = 'https://news.example/story#citation'
               AND m.title = 'First' AND m.body = 'Original' AND m.published_at = 'epoch'::timestamptz
             ORDER BY f.feed_url",
        )
        .bind(channel)
        .fetch_all(&db.pool)
        .await?;
        assert_eq!(sources, [url, "https://news.example/other"]);
        Ok(())
    }
}
