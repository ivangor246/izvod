use anyhow::{Context, Result};
use izvod_application::credentials::CredentialId;

use super::Postgres;

#[derive(sqlx::FromRow)]
pub struct SearchLease {
    pub channel_id: i32,
    pub topic: String,
    expires_at: String,
}

impl Postgres {
    pub async fn claim_due_search(&self) -> Result<Option<SearchLease>> {
        sqlx::query_as(
            "WITH due AS (
                SELECT id FROM izvod.channels
                WHERE search_interval_minutes IS NOT NULL
                  AND EXISTS (SELECT FROM izvod.integration_credentials WHERE integration = $1)
                  AND (search_lease_until IS NULL OR search_lease_until <= now())
                  AND (search_last_attempt_at IS NULL
                       OR search_last_attempt_at + search_interval_minutes * interval '1 minute' <= now())
                ORDER BY search_last_attempt_at NULLS FIRST, id LIMIT 1 FOR UPDATE SKIP LOCKED
             )
             UPDATE izvod.channels c SET search_lease_until = now() + interval '7 minutes'
             FROM due WHERE c.id = due.id
             RETURNING c.id AS channel_id, c.topic, c.search_lease_until::text AS expires_at",
        )
        .bind(CredentialId::BraveSearch.as_str())
        .fetch_optional(&self.pool)
        .await
        .context("Could not claim a scheduled web search")
    }

    pub async fn finish_search_attempt(&self, lease: SearchLease) -> Result<()> {
        sqlx::query(
            "UPDATE izvod.channels SET search_last_attempt_at = now(), search_lease_until = NULL
             WHERE id = $1 AND search_lease_until = $2::text::timestamptz",
        )
        .bind(lease.channel_id)
        .bind(lease.expires_at)
        .execute(&self.pool)
        .await
        .context("Could not finish the scheduled web search")?;
        Ok(())
    }
}
