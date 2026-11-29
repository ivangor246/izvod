use anyhow::{Context, Result};
use izvod_application::rss::{AddSourceResult, RssSourceStore};
use izvod_domain::rss::{FeedUrl, RssSource};

use super::Postgres;

impl RssSourceStore for Postgres {
    async fn source_url(&self, channel_id: i32, source_id: i32) -> Result<Option<FeedUrl>> {
        let url =
            sqlx::query_scalar::<_, String>("SELECT url FROM izvod.rss_sources WHERE channel_id = $1 AND id = $2")
                .bind(channel_id)
                .bind(source_id)
                .fetch_optional(&self.pool)
                .await
                .context("Could not load RSS source")?;
        url.map(|value| FeedUrl::parse(&value).context("Invalid stored RSS URL"))
            .transpose()
    }

    async fn add_source(&self, channel_id: i32, url: FeedUrl, authoritative: bool) -> Result<AddSourceResult> {
        let result = sqlx::query_scalar(
            "INSERT INTO izvod.rss_sources (channel_id, url, authoritative) VALUES ($1, $2, $3)
             ON CONFLICT (channel_id, url) DO NOTHING RETURNING id",
        )
        .bind(channel_id)
        .bind(url.as_str())
        .bind(authoritative)
        .fetch_optional(&self.pool)
        .await;
        match result {
            Ok(Some(id)) => Ok(AddSourceResult::Added(RssSource { id, url, authoritative })),
            Ok(None) => Ok(AddSourceResult::AlreadySubscribed),
            Err(sqlx::Error::Database(error)) if error.is_foreign_key_violation() => {
                Ok(AddSourceResult::ChannelNotFound)
            }
            Err(error) => Err(error).context("Could not add RSS source"),
        }
    }

    async fn list_sources(&self, channel_id: i32) -> Result<Option<Vec<RssSource>>> {
        let rows = sqlx::query_as::<_, (Option<i32>, Option<String>, bool)>(
            "SELECT s.id, s.url, coalesce(s.authoritative, false)
             FROM izvod.channels c LEFT JOIN izvod.rss_sources s ON s.channel_id = c.id
             WHERE c.id = $1 ORDER BY s.id",
        )
        .bind(channel_id)
        .fetch_all(&self.pool)
        .await
        .context("Could not list RSS sources")?;
        if rows.is_empty() {
            return Ok(None);
        }
        let mut sources = Vec::new();
        for (id, url, authoritative) in rows {
            if let (Some(id), Some(url)) = (id, url) {
                let url = FeedUrl::parse(&url).context("Invalid stored RSS URL")?;
                sources.push(RssSource { id, url, authoritative });
            }
        }
        Ok(Some(sources))
    }

    async fn set_authority(&self, channel_id: i32, source_id: i32, authoritative: bool) -> Result<Option<RssSource>> {
        let url = sqlx::query_scalar::<_, String>(
            "UPDATE izvod.rss_sources SET authoritative = $3 WHERE channel_id = $1 AND id = $2 RETURNING url",
        )
        .bind(channel_id)
        .bind(source_id)
        .bind(authoritative)
        .fetch_optional(&self.pool)
        .await
        .context("Could not update RSS source authority")?;
        url.map(|value| {
            Ok(RssSource {
                id: source_id,
                url: FeedUrl::parse(&value).context("Invalid stored RSS URL")?,
                authoritative,
            })
        })
        .transpose()
    }

    async fn remove_source(&self, channel_id: i32, source_id: i32) -> Result<bool> {
        let result = sqlx::query("DELETE FROM izvod.rss_sources WHERE channel_id = $1 AND id = $2")
            .bind(channel_id)
            .bind(source_id)
            .execute(&self.pool)
            .await
            .context("Could not remove RSS source")?;
        Ok(result.rows_affected() == 1)
    }
}
