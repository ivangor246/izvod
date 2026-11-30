use std::time::Duration;

use anyhow::{Context, Result};
use izvod_application::events::PreparedEvent;

use super::drafts::append_locked;
use super::evidence::save_report_locked;
use super::{Postgres, lock_channel};

#[derive(sqlx::FromRow)]
pub struct PreparationLease {
    pub channel_id: i32,
    pub event_id: i64,
    pub needs_evidence: bool,
    expires_at: String,
}

impl Postgres {
    pub async fn auto_prepare(&self, channel: i32) -> Result<Option<bool>> {
        sqlx::query_scalar("SELECT auto_prepare FROM izvod.channels WHERE id = $1")
            .bind(channel)
            .fetch_optional(&self.pool)
            .await
            .context("Could not read automatic event preparation settings")
    }

    pub async fn set_auto_prepare(&self, channel: i32, enabled: bool) -> Result<Option<bool>> {
        let mut tx = self.pool.begin().await?;
        let saved =
            sqlx::query_scalar("UPDATE izvod.channels SET auto_prepare = $2 WHERE id = $1 RETURNING auto_prepare")
                .bind(channel)
                .bind(enabled)
                .fetch_optional(&mut *tx)
                .await?;
        if saved == Some(false) {
            sqlx::query(
                "UPDATE izvod.events SET preparation_available_at = NULL
                 WHERE channel_id = $1 AND preparation_available_at IS NOT NULL",
            )
            .bind(channel)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(saved)
    }

    pub async fn claim_preparation(
        &self,
        has_credential_store: bool,
        lease: Duration,
    ) -> Result<Option<PreparationLease>> {
        sqlx::query_as(
            "WITH due AS (
                 SELECT e.channel_id, e.id, pending.needs_evidence
                 FROM izvod.events e JOIN izvod.channels c ON c.id = e.channel_id
                 CROSS JOIN LATERAL (SELECT count(*) AS total FROM izvod.materials
                                     WHERE channel_id = e.channel_id AND event_id = e.id) members
                 CROSS JOIN LATERAL (SELECT e.evidence IS NULL OR members.total <>
                     COALESCE(e.evidence_material_count, jsonb_array_length(e.evidence->'sources')::bigint)
                     AS needs_evidence) pending
                 WHERE c.auto_prepare AND (e.preparation_available_at IS NULL OR e.preparation_available_at <= now())
                   AND NOT EXISTS (SELECT FROM izvod.event_drafts WHERE channel_id = c.id AND event_id = e.id)
                   AND members.total > 0 AND (pending.needs_evidence OR EXISTS (
                       SELECT FROM jsonb_array_elements(e.evidence->'sources') source
                       WHERE source->>'role' IN ('primary', 'supporting')))
                   AND EXISTS (SELECT FROM izvod.model_settings s WHERE s.provider = 'ollama' OR
                       ($1 AND EXISTS (SELECT FROM izvod.integration_credentials WHERE integration = s.provider)))
                 ORDER BY e.id LIMIT 1 FOR NO KEY UPDATE OF c, e SKIP LOCKED
             )
             UPDATE izvod.events e SET preparation_available_at = clock_timestamp() + $2 * interval '1 second' FROM due
             WHERE e.channel_id = due.channel_id AND e.id = due.id
             RETURNING e.channel_id, e.id AS event_id, due.needs_evidence,
                       e.preparation_available_at::text AS expires_at",
        )
        .bind(has_credential_store)
        .bind(lease.as_secs_f64())
        .fetch_optional(&self.pool)
        .await
        .context("Could not claim an event for preparation")
    }

    pub async fn finish_preparation(&self, lease: PreparationLease, result: Option<&PreparedEvent>) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        let channel = lease.channel_id;
        let event = lease.event_id;
        if !lock_channel(&mut tx, channel).await? {
            return Ok(false);
        }
        let active = sqlx::query_scalar::<_, Option<i64>>(
            "UPDATE izvod.events e SET preparation_available_at =
                 CASE WHEN $4 THEN clock_timestamp() + interval '15 minutes' END
             FROM izvod.channels c WHERE e.channel_id = $1 AND e.id = $2 AND c.id = e.channel_id AND c.auto_prepare
               AND e.preparation_available_at = $3::text::timestamptz AND e.preparation_available_at > clock_timestamp()
               AND NOT EXISTS (SELECT FROM izvod.event_drafts WHERE channel_id = $1 AND event_id = $2)
             RETURNING COALESCE(e.evidence_material_count, jsonb_array_length(e.evidence->'sources')::bigint)",
        )
        .bind(channel)
        .bind(event)
        .bind(&lease.expires_at)
        .bind(result.is_none())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(checked_count) = active else { return Ok(false) };
        let saved = match result {
            Some(PreparedEvent::Evidence(checked)) if lease.needs_evidence => {
                save_report_locked(&mut tx, channel, event, checked.total_materials, &checked.report).await?
            }
            Some(PreparedEvent::Draft(version))
                if !lease.needs_evidence
                    && version.version == 1
                    && checked_count == Some(version.draft.evidence.total_materials) =>
            {
                append_locked(&mut tx, channel, event, version).await?
            }
            _ => false,
        };
        tx.commit().await?;
        Ok(saved)
    }
}
