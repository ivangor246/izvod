use anyhow::{Context, Result};
use izvod_application::events::assignment::{Assignment, Comparison};

use super::assignment::{assign_locked, candidates};
use super::{Postgres, lock_channel};

#[derive(sqlx::FromRow)]
pub struct ClassificationLease {
    pub channel_id: i32,
    pub material_id: i64,
    expires_at: String,
}

impl Postgres {
    pub async fn auto_classify(&self, channel_id: i32) -> Result<Option<bool>> {
        sqlx::query_scalar("SELECT auto_classify FROM izvod.channels WHERE id = $1")
            .bind(channel_id)
            .fetch_optional(&self.pool)
            .await
            .context("Could not read automatic classification settings")
    }

    pub async fn set_auto_classify(&self, channel_id: i32, enabled: bool) -> Result<Option<bool>> {
        sqlx::query_scalar("UPDATE izvod.channels SET auto_classify = $2 WHERE id = $1 RETURNING auto_classify")
            .bind(channel_id)
            .bind(enabled)
            .fetch_optional(&self.pool)
            .await
            .context("Could not update automatic classification settings")
    }

    pub async fn claim_classification(&self, has_credential_store: bool) -> Result<Option<ClassificationLease>> {
        sqlx::query_as(
            "WITH due AS (
                SELECT m.id FROM izvod.materials m JOIN izvod.channels c ON c.id = m.channel_id
                WHERE c.auto_classify AND m.event_id IS NULL AND NOT m.classification_review_required
                  AND m.assessment IS NOT NULL AND m.assessment->>'topic' = c.topic
                  AND m.assessment #>> '{result,relevance}' IN ('medium', 'high')
                  AND m.assessment #>> '{result,timeliness}' IN ('medium', 'high')
                  AND m.assessment #>> '{result,interest}' IN ('medium', 'high')
                  AND (m.classification_available_at IS NULL OR m.classification_available_at <= now())
                  AND (NOT EXISTS (SELECT FROM izvod.events WHERE channel_id = c.id) OR
                       EXISTS (SELECT FROM izvod.model_settings s WHERE s.provider = 'ollama' OR
                         ($1 AND EXISTS (SELECT FROM izvod.integration_credentials WHERE integration = s.provider))))
                ORDER BY m.id LIMIT 1 FOR NO KEY UPDATE OF m SKIP LOCKED
             )
             UPDATE izvod.materials m SET classification_available_at = now() + interval '2 minutes'
             FROM due WHERE m.id = due.id
             RETURNING m.channel_id, m.id AS material_id, m.classification_available_at::text AS expires_at",
        )
        .bind(has_credential_store)
        .fetch_optional(&self.pool)
        .await
        .context("Could not claim a material for classification")
    }

    pub async fn finish_classification(
        &self,
        lease: ClassificationLease,
        comparison: Option<Comparison>,
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        if !lock_channel(&mut tx, lease.channel_id).await? {
            return Ok(());
        }
        // A replacement assessment clears the lease. Topic and opt-in can change during inference.
        let active = sqlx::query(
            "SELECT m.id FROM izvod.materials m JOIN izvod.channels c ON c.id = m.channel_id
             WHERE m.id = $1 AND c.id = $2 AND c.auto_classify AND m.event_id IS NULL
               AND m.assessment->>'topic' = c.topic AND m.classification_available_at = $3::text::timestamptz
               AND m.classification_available_at > clock_timestamp() FOR NO KEY UPDATE OF m",
        )
        .bind(lease.material_id)
        .bind(lease.channel_id)
        .bind(lease.expires_at)
        .fetch_optional(&mut *tx)
        .await?;
        if active.is_none() {
            return Ok(());
        }
        let (review_required, retry_seconds) = if let Some(comparison) = comparison {
            if let Some(decision) = comparison.decision() {
                if let Assignment::Assigned(_) =
                    assign_locked(&mut tx, lease.channel_id, lease.material_id, decision).await?
                {
                    tx.commit().await?;
                    return Ok(());
                }
                (false, 5)
            } else {
                let still_ambiguous = candidates(&mut tx, lease.channel_id).await? == comparison.candidates;
                (still_ambiguous, 5)
            }
        } else {
            (false, 900)
        };
        sqlx::query(
            "UPDATE izvod.materials SET classification_review_required = $2,
                classification_available_at = CASE WHEN NOT $2 THEN now() + $3 * interval '1 second' END
             WHERE id = $1",
        )
        .bind(lease.material_id)
        .bind(review_required)
        .bind(f64::from(retry_seconds))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
