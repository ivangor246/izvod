use std::num::NonZeroU8;

use anyhow::{Context, Result};
use izvod_application::delivery::Delivery;
use izvod_application::events::listing::{DraftSummary, EventQueue, EventReader, EventSummary};
use sqlx::types::Json;

use super::Postgres;
use super::drafts::review_status;

#[derive(sqlx::FromRow)]
struct EventRow {
    id: i64,
    title: String,
    material_count: i64,
    version: Option<i64>,
    owner_approved: Option<bool>,
    delivery: Option<Json<Delivery>>,
}

impl From<EventRow> for EventSummary {
    fn from(row: EventRow) -> Self {
        Self {
            id: row.id,
            title: row.title,
            material_count: row.material_count,
            draft: row.version.map(|version| DraftSummary {
                version,
                review_status: review_status(row.owner_approved),
            }),
            delivery: row.delivery.map(|receipt| receipt.0),
        }
    }
}

impl EventReader for Postgres {
    async fn list_events(
        &self,
        channel: i32,
        queue: Option<EventQueue>,
        before_id: Option<i64>,
        limit: NonZeroU8,
    ) -> Result<Option<Vec<EventSummary>>> {
        let rows = sqlx::query_as::<_, EventRow>(
            "SELECT e.id, COALESCE(e.evidence->>'claim', article.title) AS title,
                    (SELECT count(*) FROM izvod.materials WHERE channel_id = e.channel_id AND event_id = e.id)
                        AS material_count,
                    draft.version, draft.owner_approved, attempt.delivery
             FROM izvod.events e
             CROSS JOIN LATERAL (
                 SELECT COALESCE(NULLIF(btrim(title), ''), article_url) AS title FROM izvod.materials
                 WHERE channel_id = e.channel_id AND event_id = e.id ORDER BY id DESC LIMIT 1
             ) article
             LEFT JOIN LATERAL (
                 SELECT version, owner_approved FROM izvod.event_drafts
                 WHERE channel_id = e.channel_id AND event_id = e.id ORDER BY version DESC LIMIT 1
             ) draft ON true
             LEFT JOIN LATERAL (
                 SELECT d.state, to_jsonb(d) AS delivery FROM izvod.telegram_deliveries d
                 WHERE channel_id = e.channel_id AND event_id = e.id ORDER BY attempt_id DESC LIMIT 1
             ) attempt ON true
             WHERE e.channel_id = $1 AND e.merged_into IS NULL AND ($2::bigint IS NULL OR e.id < $2)
               AND (NOT $4 OR (draft.version IS NOT NULL AND draft.owner_approved IS NULL
                               AND (attempt.state IS NULL OR attempt.state = 'not_sent')))
               AND (NOT $5 OR attempt.state = 'unconfirmed')
             ORDER BY e.id DESC LIMIT $3",
        )
        .bind(channel)
        .bind(before_id)
        .bind(i64::from(limit.get()))
        .bind(queue == Some(EventQueue::Review))
        .bind(queue == Some(EventQueue::Unconfirmed))
        .fetch_all(&self.pool)
        .await
        .context("Could not list channel events")?;
        if rows.is_empty() && !self.channel_exists(channel).await? {
            return Ok(None);
        }
        Ok(Some(rows.into_iter().map(EventSummary::from).collect()))
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::channels::ChannelStore;
    use izvod_application::delivery::DeliveryStatus;
    use izvod_application::events::drafts::{DraftStore, ReviewStatus, edit};
    use izvod_domain::channels::ChannelSettings;

    use super::super::draft_fixture::{draft_fixture, draft_fixture_in};
    use super::*;

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn events_are_paged_within_the_channel_after_filtering_latest_states() -> Result<()> {
        let db = Postgres::connect().await?;
        let (channel, event, revision) = draft_fixture(&db).await?;
        let (newer, _) = draft_fixture_in(&db, channel).await?;
        let empty = db.insert_channel(ChannelSettings::new("Other", "Art")?).await?.id;
        let one = NonZeroU8::new(1).unwrap();
        assert!(db.list_events(empty, None, None, one).await?.unwrap().is_empty());
        assert!(db.list_events(-1, None, None, one).await?.is_none());
        let (other, _, _) = draft_fixture(&db).await?;
        assert_ne!(channel, other);
        sqlx::query("UPDATE izvod.events SET evidence = NULL WHERE channel_id = $1 AND id = $2")
            .bind(channel)
            .bind(newer)
            .execute(&db.pool)
            .await?;
        let article = "https://example.org/latest";
        sqlx::query(
            "INSERT INTO izvod.materials (channel_id, event_id, article_url, url_digest)
                     VALUES ($1, $2, $3, sha256(convert_to($3, 'UTF8')))",
        )
        .bind(channel)
        .bind(newer)
        .bind(article)
        .execute(&db.pool)
        .await?;
        let page = db.list_events(channel, None, None, one).await?.unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!((page[0].id, page[0].material_count), (newer, 2));
        assert_eq!(page[0].title, article);
        assert!(page[0].draft.is_none() && page[0].delivery.is_none());
        let page = db.list_events(channel, None, Some(newer), one).await?.unwrap();
        assert_eq!(page[0].id, event);
        assert_eq!(page[0].title, revision.draft.evidence.report.claim);
        assert!(
            db.list_events(channel, None, Some(event), one)
                .await?
                .unwrap()
                .is_empty()
        );

        db.append_draft(channel, event, &revision).await?;
        let review = Some(EventQueue::Review);
        let unconfirmed = Some(EventQueue::Unconfirmed);
        let page = db.list_events(channel, review, None, one).await?.unwrap();
        assert_eq!(page[0].id, event);
        assert_eq!(page[0].draft.as_ref().unwrap().review_status, ReviewStatus::Pending);
        db.review_draft(channel, event, 1, ReviewStatus::Approved).await?;
        assert!(db.list_events(channel, review, None, one).await?.unwrap().is_empty());
        let attempt: i64 = sqlx::query_scalar(
            "INSERT INTO izvod.telegram_deliveries (channel_id, event_id, version, bot_id, chat_id)
             VALUES ($1, $2, 1, 5, -42) RETURNING attempt_id",
        )
        .bind(channel)
        .bind(event)
        .fetch_one(&db.pool)
        .await?;
        let text = format!("Edited {}", revision.draft.text);
        edit(&db, channel, event, 1, &text).await.unwrap();
        let page = db.list_events(channel, unconfirmed, None, one).await?.unwrap();
        let delivery = page[0].delivery.as_ref().unwrap();
        assert_eq!((delivery.attempt_id, delivery.version), (attempt, 1));
        assert!(matches!(delivery.status, DeliveryStatus::Unconfirmed));
        assert_eq!(page[0].draft.as_ref().unwrap().version, 2);
        assert!(db.list_events(channel, review, None, one).await?.unwrap().is_empty());
        db.resolve_delivery(channel, event, attempt, None).await?;
        assert!(
            db.list_events(channel, unconfirmed, None, one)
                .await?
                .unwrap()
                .is_empty()
        );
        assert_eq!(db.list_events(channel, review, None, one).await?.unwrap()[0].id, event);

        sqlx::query(
            "INSERT INTO izvod.telegram_deliveries (channel_id, event_id, version, bot_id, chat_id,
                         state, message_id) VALUES ($1, $2, 2, 5, -42, 'sent', 11)",
        )
        .bind(channel)
        .bind(event)
        .execute(&db.pool)
        .await?;
        assert!(db.list_events(channel, review, None, one).await?.unwrap().is_empty());
        let page = db.list_events(channel, None, Some(newer), one).await?.unwrap();
        assert!(matches!(
            page[0].delivery.as_ref().unwrap().status,
            DeliveryStatus::Sent { message_id: 11 }
        ));
        Ok(())
    }
}
