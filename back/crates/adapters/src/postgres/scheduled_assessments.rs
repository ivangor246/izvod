use std::time::Duration;

use anyhow::{Context, Result};
use izvod_application::assessment::SavedAssessment;
use sqlx::types::Json;

use super::Postgres;

#[derive(sqlx::FromRow)]
pub struct AssessmentLease {
    pub channel_id: i32,
    pub material_id: i64,
    expires_at: String,
}

impl Postgres {
    pub async fn auto_assess(&self, channel_id: i32) -> Result<Option<bool>> {
        sqlx::query_scalar("SELECT auto_assess FROM izvod.channels WHERE id = $1")
            .bind(channel_id)
            .fetch_optional(&self.pool)
            .await
            .context("Could not read automatic assessment settings")
    }

    pub async fn set_auto_assess(&self, channel_id: i32, enabled: bool) -> Result<Option<bool>> {
        sqlx::query_scalar("UPDATE izvod.channels SET auto_assess = $2 WHERE id = $1 RETURNING auto_assess")
            .bind(channel_id)
            .bind(enabled)
            .fetch_optional(&self.pool)
            .await
            .context("Could not update automatic assessment settings")
    }

    pub async fn claim_assessment(
        &self,
        has_credential_store: bool,
        lease: Duration,
    ) -> Result<Option<AssessmentLease>> {
        sqlx::query_as(
            "WITH due AS (
                SELECT m.id FROM izvod.materials m JOIN izvod.channels c ON c.id = m.channel_id
                WHERE c.auto_assess AND m.assessment IS NULL
                  AND (m.assessment_available_at IS NULL OR m.assessment_available_at <= now())
                  AND EXISTS (SELECT FROM izvod.model_settings s WHERE s.provider = 'ollama' OR
                      ($1 AND EXISTS (SELECT FROM izvod.integration_credentials WHERE integration = s.provider)))
                ORDER BY m.id LIMIT 1 FOR UPDATE OF m SKIP LOCKED
             )
             UPDATE izvod.materials m SET assessment_available_at = now() + $2 * interval '1 second'
             FROM due WHERE m.id = due.id
             RETURNING m.channel_id, m.id AS material_id, m.assessment_available_at::text AS expires_at",
        )
        .bind(has_credential_store)
        .bind(lease.as_secs_f64())
        .fetch_optional(&self.pool)
        .await
        .context("Could not claim a material for assessment")
    }

    pub async fn finish_assessment(&self, lease: AssessmentLease, result: Option<&SavedAssessment>) -> Result<()> {
        sqlx::query(
            "UPDATE izvod.materials SET assessment = $3,
                assessment_available_at = CASE WHEN $3::jsonb IS NULL THEN now() + interval '15 minutes' END
             WHERE id = $1 AND assessment IS NULL AND assessment_available_at = $2::text::timestamptz
               AND assessment_available_at > now()",
        )
        .bind(lease.material_id)
        .bind(lease.expires_at)
        .bind(result.map(Json))
        .execute(&self.pool)
        .await
        .context("Could not finish the background assessment")?;
        Ok(())
    }
}
