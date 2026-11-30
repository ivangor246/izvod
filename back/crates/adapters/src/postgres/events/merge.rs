use anyhow::Result;
use izvod_application::events::MergeEvents;

use super::{Postgres, lock_channel};

impl Postgres {
    pub async fn merge_events(&self, channel: i32, source: i64, target: i64) -> Result<MergeEvents> {
        let mut tx = self.pool.begin().await?;
        if !lock_channel(&mut tx, channel).await? {
            return Ok(MergeEvents::Missing);
        }
        let rows: Vec<(i64, Option<i64>)> =
            sqlx::query_as("SELECT id, merged_into FROM izvod.events WHERE channel_id = $1 AND id IN ($2, $3)")
                .bind(channel)
                .bind(source)
                .bind(target)
                .fetch_all(&mut *tx)
                .await?;
        if source == target {
            return Ok(MergeEvents::Conflict);
        }
        let (Some(source_row), Some(target_row)) = (
            rows.iter().find(|(id, _)| *id == source),
            rows.iter().find(|(id, _)| *id == target),
        ) else {
            return Ok(MergeEvents::Missing);
        };
        if let Some(survivor) = source_row.1 {
            return Ok(if survivor == target_row.1.unwrap_or(target) {
                MergeEvents::Merged(survivor)
            } else {
                MergeEvents::Conflict
            });
        }
        if target_row.1.is_some() {
            return Ok(MergeEvents::Conflict);
        }
        let protected: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM izvod.telegram_deliveries WHERE channel_id = $1 AND
               ((event_id IN ($2, $3) AND state IN ('queued', 'unconfirmed')) OR (event_id = $2 AND state = 'sent')))",
        )
        .bind(channel)
        .bind(source)
        .bind(target)
        .fetch_one(&mut *tx)
        .await?;
        if protected {
            return Ok(MergeEvents::Conflict);
        }

        sqlx::query("UPDATE izvod.materials SET event_id = $3 WHERE channel_id = $1 AND event_id = $2")
            .bind(channel)
            .bind(source)
            .bind(target)
            .execute(&mut *tx)
            .await?;
        // Keep historical drafts and receipts at their original IDs. Flatten earlier redirects on a later merge.
        sqlx::query(
            "UPDATE izvod.events SET merged_into = $3, preparation_available_at = NULL
             WHERE channel_id = $1 AND (id = $2 OR merged_into = $2)",
        )
        .bind(channel)
        .bind(source)
        .bind(target)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE izvod.events SET evidence = NULL, evidence_material_count = NULL, preparation_available_at = NULL
             WHERE channel_id = $1 AND id = $2",
        )
        .bind(channel)
        .bind(target)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE izvod.materials m SET matching_event_ids = ARRAY(
                 SELECT CASE WHEN candidate = $2 THEN $3 ELSE candidate END AS survivor
                 FROM unnest(m.matching_event_ids) WITH ORDINALITY AS suggestions(candidate, position)
                 GROUP BY survivor ORDER BY min(position)
             ) WHERE m.channel_id = $1 AND $2 = ANY(m.matching_event_ids)",
        )
        .bind(channel)
        .bind(source)
        .bind(target)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(MergeEvents::Merged(target))
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::events::EventStore;
    use izvod_application::events::assignment::{Assignment, AssignmentStore, Decision};
    use izvod_application::events::drafts::DraftStore;
    use izvod_application::events::evidence::EvidenceStore;

    use super::super::draft_fixture::{draft_fixture, draft_fixture_in};
    use super::*;

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn merging_preserves_history_and_cannot_redirect_a_delivery() -> Result<()> {
        let db = Postgres::connect().await?;
        let (channel, target, draft) = draft_fixture(&db).await?;
        let (source, old_draft) = draft_fixture_in(&db, channel).await?;
        let (other, wrong, _) = draft_fixture(&db).await?;
        db.append_draft(channel, source, &old_draft).await?;
        db.append_draft(channel, target, &draft).await?;
        assert_eq!(db.merge_events(channel, source, wrong).await?, MergeEvents::Missing);
        assert_eq!(db.merge_events(other, source, wrong).await?, MergeEvents::Missing);
        sqlx::query(
            "INSERT INTO izvod.telegram_deliveries (channel_id,event_id,version,chat_id,bot_id,state)
             VALUES ($1,$2,1,-42,17,'queued')",
        )
        .bind(channel)
        .bind(source)
        .execute(&db.pool)
        .await?;
        assert_eq!(db.merge_events(channel, source, target).await?, MergeEvents::Conflict);
        assert_eq!(db.merge_events(channel, target, source).await?, MergeEvents::Conflict);
        sqlx::query("UPDATE izvod.telegram_deliveries SET state = 'not_sent' WHERE channel_id = $1")
            .bind(channel)
            .execute(&db.pool)
            .await?;
        let pending: i64 = sqlx::query_scalar(
            "INSERT INTO izvod.materials(channel_id, article_url, url_digest, classification_review_required,
                                        matching_event_ids)
             VALUES ($1, 'https://example.org/review', sha256('https://example.org/review'::bytea), true, ARRAY[$2,$3])
             RETURNING id",
        )
        .bind(channel)
        .bind(source)
        .bind(target)
        .fetch_one(&db.pool)
        .await?;
        let (first, replay) = tokio::try_join!(
            db.merge_events(channel, source, target),
            db.merge_events(channel, source, target)
        )?;
        assert_eq!(first, MergeEvents::Merged(target));
        assert_eq!(replay, first);
        let suggestions: Vec<i64> = sqlx::query_scalar("SELECT matching_event_ids FROM izvod.materials WHERE id = $1")
            .bind(pending)
            .fetch_one(&db.pool)
            .await?;
        assert_eq!(suggestions, [target]);
        let retired = db.find_event(channel, source).await?.unwrap();
        assert_eq!(retired.merged_into, Some(target));
        assert!(retired.material_ids.is_empty());
        let members = db.find_event(channel, target).await?.unwrap().material_ids;
        assert_eq!(members.len(), 2);
        assert_eq!(
            db.assign(channel, members[0], Decision::Reviewed(source)).await?,
            Assignment::Missing
        );
        assert!(db.saved_evidence(channel, target).await?.is_none());
        assert!(db.find_draft(channel, source, Some(1)).await?.is_some());
        assert!(db.draft_settings(channel, source).await?.is_none());
        let (survivor, _) = draft_fixture_in(&db, channel).await?;
        assert_eq!(
            db.merge_events(channel, target, survivor).await?,
            MergeEvents::Merged(survivor)
        );
        assert_eq!(
            db.merge_events(channel, source, target).await?,
            MergeEvents::Merged(survivor)
        );
        Ok(())
    }
}
