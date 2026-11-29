use anyhow::Result;
use izvod_application::events::evidence::{
    Article, EventEvidence, EvidenceReport, EvidenceSample, EvidenceStore, MAX_REPORTS,
};
use izvod_domain::evidence::EvidencePolicy;
use jiff::Timestamp;
use sqlx::Row;
use sqlx::types::Json;

use super::{Postgres, lock_channel};
use crate::postgres::channels::decode_policy;

impl EvidenceStore for Postgres {
    async fn evidence_sample(&self, channel: i32, event: i64) -> Result<Option<EvidenceSample>> {
        let rows = sqlx::query(
            "SELECT id, article_url, title, body, (extract(epoch FROM published_at) * 1000000)::bigint AS published_us,
                (SELECT count(*) FROM izvod.materials WHERE channel_id = $1 AND event_id = $2) AS total
             FROM izvod.materials WHERE channel_id = $1 AND event_id = $2 ORDER BY id DESC LIMIT $3",
        )
        .bind(channel)
        .bind(event)
        .bind(MAX_REPORTS as i64)
        .fetch_all(&self.pool)
        .await?;
        let Some(first) = rows.first() else { return Ok(None) };
        let total_materials = first.try_get("total")?;
        let articles = rows
            .into_iter()
            .map(|row| {
                let date: Option<i64> = row.try_get("published_us")?;
                Ok(Article {
                    id: row.try_get("id")?,
                    article_url: row.try_get("article_url")?,
                    title: row.try_get("title")?,
                    body: row.try_get("body")?,
                    published_at: date.map(Timestamp::from_microsecond).transpose()?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Some(EvidenceSample {
            articles,
            total_materials,
        }))
    }

    async fn save_evidence(
        &self,
        channel: i32,
        event: i64,
        total: i64,
        report: &EvidenceReport,
    ) -> Result<Option<EvidencePolicy>> {
        let mut tx = self.pool.begin().await?;
        if !lock_channel(&mut tx, channel).await? {
            return Ok(None);
        }
        // Event membership is append-only; every attachment uses the same channel lock.
        let row = sqlx::query_as::<_, (String, Option<i16>)>(
            "UPDATE izvod.events e SET evidence = $4 FROM izvod.channels c
             WHERE c.id = $1 AND e.channel_id = c.id AND e.id = $2
               AND (SELECT count(*) FROM izvod.materials WHERE channel_id = $1 AND event_id = $2) = $3
             RETURNING c.evidence_mode, c.minimum_evidence_score",
        )
        .bind(channel)
        .bind(event)
        .bind(total)
        .bind(Json(report))
        .fetch_optional(&mut *tx)
        .await?;
        let policy = row.map(decode_policy).transpose()?;
        tx.commit().await?;
        Ok(policy)
    }

    async fn saved_evidence(&self, channel: i32, event: i64) -> Result<Option<EventEvidence>> {
        let row = sqlx::query(
            "SELECT e.evidence, c.evidence_mode, c.minimum_evidence_score,
                 (SELECT count(*) FROM izvod.materials WHERE channel_id = $1 AND event_id = $2) AS total
             FROM izvod.events e JOIN izvod.channels c ON c.id = e.channel_id
             WHERE e.channel_id = $1 AND e.id = $2 AND e.evidence IS NOT NULL",
        )
        .bind(channel)
        .bind(event)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            let report: Json<EvidenceReport> = row.try_get("evidence")?;
            let policy = decode_policy((row.try_get("evidence_mode")?, row.try_get("minimum_evidence_score")?))?;
            Ok(report.0.evaluate(policy, row.try_get("total")?))
        })
        .transpose()
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::channels::ChannelStore;
    use izvod_application::events::assignment::{AssignmentStore, Decision};
    use izvod_application::events::evidence::{CitedFinding, Finding, SourceRole};
    use izvod_application::events::{EventStore, ReviewedGroups, SaveEvents};
    use izvod_domain::channels::ChannelSettings;

    use super::*;

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn evidence_follows_membership_and_current_policy() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("News", "Space")?).await?.id;
        let other = db.insert_channel(ChannelSettings::new("Other", "Science")?).await?.id;
        let ids: Vec<i64> = sqlx::query_scalar(
            "INSERT INTO izvod.materials (channel_id, article_url, url_digest)
             SELECT $1, url, sha256(convert_to(url, 'UTF8')) FROM
             (SELECT 'https://example.org/' || n AS url FROM generate_series(1, 9) n) urls RETURNING id",
        )
        .bind(channel)
        .fetch_all(&db.pool)
        .await?;
        let batch = ReviewedGroups::new(vec![vec![ids[0]]]).unwrap();
        let SaveEvents::Saved { events, .. } = db.save_events(channel, &batch).await? else {
            anyhow::bail!("Expected one saved event");
        };
        let event = events[0].id;
        assert!(db.saved_evidence(channel, event).await?.is_none());
        assert!(db.evidence_sample(other, event).await?.is_none());
        let sample = db.evidence_sample(channel, event).await?.unwrap();
        let report = EvidenceReport {
            claim: "Launch".into(),
            reason: "Flight log".into(),
            score: None,
            provider: "ollama".into(),
            model: "fixture".into(),
            checked_at: Timestamp::UNIX_EPOCH,
            sources: vec![CitedFinding {
                article_url: sample.articles[0].article_url.clone(),
                finding: Finding {
                    material_id: ids[0],
                    role: SourceRole::Primary,
                    origin_id: Some(ids[0]),
                },
            }],
        };
        assert_eq!(
            db.save_evidence(channel, event, sample.total_materials, &report)
                .await?,
            Some(EvidencePolicy::default())
        );
        assert!(db.saved_evidence(channel, event).await?.unwrap().policy_accepted);
        assert!(db.saved_evidence(other, event).await?.is_none());
        db.update_evidence_policy(channel, EvidencePolicy::TwoIndependentSources)
            .await?;
        assert!(!db.saved_evidence(channel, event).await?.unwrap().policy_accepted);
        db.update_evidence_policy(channel, EvidencePolicy::default()).await?;
        for id in &ids[1..] {
            db.assign(channel, *id, Decision::Reviewed(event)).await?;
        }
        assert!(
            db.save_evidence(channel, event, sample.total_materials, &report)
                .await?
                .is_none()
        );
        let saved = db.saved_evidence(channel, event).await?.unwrap();
        assert!(!saved.policy_accepted);
        assert_eq!(saved.report.sources.len(), 1);
        let sample = db.evidence_sample(channel, event).await?.unwrap();
        assert_eq!(sample.total_materials, 9);
        assert_eq!(sample.articles.len(), MAX_REPORTS);
        Ok(())
    }
}
