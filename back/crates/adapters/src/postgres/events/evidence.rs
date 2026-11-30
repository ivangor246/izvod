use anyhow::Result;
use izvod_application::events::evidence::{
    Article, EventEvidence, EvidenceReport, EvidenceSample, EvidenceStore, MAX_REPORTS,
};
use jiff::Timestamp;
use sqlx::types::Json;
use sqlx::{PgConnection, Row};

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
    ) -> Result<Option<EventEvidence>> {
        let mut tx = self.pool.begin().await?;
        if !lock_channel(&mut tx, channel).await? {
            return Ok(None);
        }
        if !save_report_locked(&mut tx, channel, event, total, report).await? {
            return Ok(None);
        }
        let saved = read_evidence(&mut tx, channel, event).await?;
        tx.commit().await?;
        Ok(saved)
    }

    async fn saved_evidence(&self, channel: i32, event: i64) -> Result<Option<EventEvidence>> {
        read_evidence(&mut *self.pool.acquire().await?, channel, event).await
    }
}

pub(super) async fn save_report_locked(
    connection: &mut PgConnection,
    channel: i32,
    event: i64,
    total: i64,
    report: &EvidenceReport,
) -> Result<bool> {
    // Active events only gain members. Merges retire the source and share the channel lock with attachments.
    let updated = sqlx::query(
        "UPDATE izvod.events SET evidence = $4, evidence_material_count = $3, preparation_available_at = NULL
         WHERE channel_id = $1 AND id = $2 AND merged_into IS NULL
           AND (SELECT count(*) FROM izvod.materials WHERE channel_id = $1 AND event_id = $2) = $3",
    )
    .bind(channel)
    .bind(event)
    .bind(total)
    .bind(Json(report))
    .execute(connection)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub(super) async fn read_evidence(
    connection: &mut PgConnection,
    channel: i32,
    event: i64,
) -> Result<Option<EventEvidence>> {
    let row = sqlx::query(
        "SELECT e.evidence, c.evidence_mode, c.minimum_evidence_score,
                 ARRAY(SELECT source.material_id
                       FROM jsonb_to_recordset(e.evidence->'sources') AS source(material_id bigint)
                       WHERE EXISTS (
                           SELECT FROM izvod.material_feeds f JOIN izvod.rss_sources s
                             ON s.channel_id = e.channel_id AND s.url = f.feed_url
                           WHERE f.material_id = source.material_id AND f.matches_saved_content AND s.authoritative
                       ) ORDER BY source.material_id) AS authoritative_ids,
                 (SELECT count(*) FROM izvod.materials WHERE channel_id = $1 AND event_id = $2) AS total
             FROM izvod.events e JOIN izvod.channels c ON c.id = e.channel_id
             WHERE e.channel_id = $1 AND e.id = $2 AND e.evidence IS NOT NULL",
    )
    .bind(channel)
    .bind(event)
    .fetch_optional(connection)
    .await?;
    row.map(|row| {
        let report: Json<EvidenceReport> = row.try_get("evidence")?;
        let policy = decode_policy((row.try_get("evidence_mode")?, row.try_get("minimum_evidence_score")?))?;
        Ok(report
            .0
            .evaluate(policy, row.try_get("total")?, row.try_get("authoritative_ids")?))
    })
    .transpose()
}

#[cfg(test)]
mod tests {
    use izvod_application::channels::ChannelStore;
    use izvod_application::events::assignment::{AssignmentStore, Decision};
    use izvod_application::events::evidence::{CitedFinding, Finding, SourceRole};
    use izvod_application::events::{EventStore, ReviewedGroups, SaveEvents};
    use izvod_application::rss::collection::MaterialStore;
    use izvod_application::rss::{AddSourceResult, RssSourceStore};
    use izvod_domain::channels::ChannelSettings;
    use izvod_domain::evidence::EvidencePolicy;
    use izvod_domain::rss::{FeedEntry, FeedUrl};
    use izvod_domain::web_url::WebUrl;

    use super::*;

    async fn check_feed_authority(
        db: &Postgres,
        channel: i32,
        other: i32,
        event: i64,
        article: &Article,
    ) -> Result<()> {
        let url = "https://example.org/feed";
        let AddSourceResult::Added(feed) = db.add_source(channel, FeedUrl::parse(url).unwrap(), false).await? else {
            anyhow::bail!("Expected a new RSS source");
        };
        db.add_source(other, FeedUrl::parse(url).unwrap(), true).await?;
        let mut entry = FeedEntry {
            article_url: WebUrl::parse(&article.article_url).unwrap(),
            title: Some("Another headline".into()),
            body: article.body.clone(),
            published_at: None,
        };
        db.set_authority(channel, feed.id, true).await?;
        db.save_entries(channel, feed.id, std::slice::from_ref(&entry)).await?;
        let saved = db.saved_evidence(channel, event).await?.unwrap();
        assert!(saved.authoritative_material_ids.is_empty());
        assert!(!saved.policy_accepted);

        entry.title.clone_from(&article.title);
        db.save_entries(channel, feed.id, std::slice::from_ref(&entry)).await?;
        entry.title = Some("A later revision".into());
        db.save_entries(channel, feed.id, &[entry]).await?;
        let saved = db.saved_evidence(channel, event).await?.unwrap();
        assert_eq!(saved.authoritative_material_ids, [article.id]);
        assert!(saved.policy_accepted);

        db.set_authority(channel, feed.id, false).await?;
        assert!(!db.saved_evidence(channel, event).await?.unwrap().policy_accepted);
        db.set_authority(channel, feed.id, true).await?;
        assert!(db.remove_source(channel, feed.id).await?);
        assert!(!db.saved_evidence(channel, event).await?.unwrap().policy_accepted);
        Ok(())
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn evidence_follows_membership_and_current_policy() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("News", "Space")?).await?.id;
        let other = db.insert_channel(ChannelSettings::new("Other", "Science")?).await?.id;
        let ids: Vec<i64> = sqlx::query_scalar(
            "INSERT INTO izvod.materials (channel_id, article_url, title, url_digest)
             SELECT $1, url, 'Flight log', sha256(convert_to(url, 'UTF8')) FROM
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
        assert!(
            db.save_evidence(channel, event, sample.total_materials, &report)
                .await?
                .unwrap()
                .policy_accepted
        );
        assert!(db.saved_evidence(channel, event).await?.unwrap().policy_accepted);
        assert!(db.saved_evidence(other, event).await?.is_none());
        db.update_evidence_policy(channel, EvidencePolicy::TwoIndependentSources)
            .await?;
        assert!(!db.saved_evidence(channel, event).await?.unwrap().policy_accepted);
        check_feed_authority(&db, channel, other, event, &sample.articles[0]).await?;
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
