use anyhow::{Context, Result};

use super::Postgres;

#[derive(sqlx::FromRow)]
pub struct FeedLease {
    pub channel_id: i32,
    pub source_id: i32,
    expires_at: String,
}

impl Postgres {
    pub async fn claim_due_feed(&self) -> Result<Option<FeedLease>> {
        sqlx::query_as(
            "WITH due AS (
                SELECT s.id FROM izvod.rss_sources s JOIN izvod.channels c ON c.id = s.channel_id
                WHERE c.collection_interval_minutes IS NOT NULL
                  AND (s.lease_until IS NULL OR s.lease_until <= now())
                  AND (s.last_attempt_at IS NULL
                       OR s.last_attempt_at + c.collection_interval_minutes * interval '1 minute' <= now())
                ORDER BY s.last_attempt_at NULLS FIRST, s.id LIMIT 1 FOR UPDATE OF s SKIP LOCKED
             )
             UPDATE izvod.rss_sources s SET lease_until = now() + interval '1 minute'
             FROM due WHERE s.id = due.id
             RETURNING s.channel_id, s.id AS source_id, s.lease_until::text AS expires_at",
        )
        .fetch_optional(&self.pool)
        .await
        .context("Could not claim a scheduled RSS subscription")
    }

    pub async fn finish_feed_attempt(&self, lease: FeedLease) -> Result<()> {
        // An expired worker must not release a newer worker's lease.
        sqlx::query(
            "UPDATE izvod.rss_sources SET last_attempt_at = now(), lease_until = NULL
             WHERE id = $1 AND lease_until = $2::text::timestamptz",
        )
        .bind(lease.source_id)
        .bind(lease.expires_at)
        .execute(&self.pool)
        .await
        .context("Could not finish the scheduled RSS attempt")?;
        Ok(())
    }
}
