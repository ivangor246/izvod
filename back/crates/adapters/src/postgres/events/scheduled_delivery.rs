use anyhow::Result;
use izvod_application::delivery::{Delivery, PendingDelivery};
use izvod_application::events::drafts::Draft;
use izvod_application::telegram::TelegramDestination;
use izvod_domain::publication_settings::{PostFormat, PublicationSettings};
use sqlx::PgConnection;
use sqlx::types::Json;

use super::Postgres;
use super::delivery::record_attempt;
use super::drafts::inputs_current;

pub enum QueuedDispatch {
    Idle,
    Discarded,
    Ready(PendingDelivery),
}

#[derive(sqlx::FromRow)]
struct QueuedPost {
    channel_id: i32,
    event_id: i64,
    post_language: String,
    post_style: String,
    post_max_characters: i32,
    content: Json<Draft>,
    owner_approved: Option<bool>,
    auto_publish: bool,
    dispatchable: bool,
}

#[derive(sqlx::FromRow)]
struct DueChannel {
    id: i32,
    local_minute: String,
    post_language: String,
    post_style: String,
    post_max_characters: i32,
    auto_publish: bool,
    telegram_destination: Json<TelegramDestination>,
}

impl Postgres {
    pub async fn queue_publication_slot(&self) -> Result<bool> {
        self.queue_publication_slot_at(None).await
    }

    async fn queue_publication_slot_at(&self, unix_seconds: Option<i64>) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        let channel = sqlx::query_as::<_, DueChannel>(
            "WITH tick AS (
                 SELECT date_trunc('minute', COALESCE(to_timestamp($1::bigint), transaction_timestamp())) AS utc
             )
             SELECT c.id, to_char(wall.minute, 'YYYY-MM-DD HH24:MI') AS local_minute, c.post_language, c.post_style,
                    c.post_max_characters, c.auto_publish, c.telegram_destination
             FROM izvod.channels c CROSS JOIN tick
             CROSS JOIN LATERAL (SELECT tick.utc AT TIME ZONE c.publication_time_zone AS minute) wall
             WHERE c.publication_slots <> '[]'::jsonb AND c.telegram_destination IS NOT NULL
               AND EXISTS (SELECT FROM izvod.integration_credentials WHERE integration = 'telegram')
               AND (c.publication_checked_at IS NULL OR c.publication_checked_at < tick.utc)
               AND c.publication_slots @> jsonb_build_array(jsonb_build_object(
                   'weekday', extract(isodow FROM wall.minute)::integer, 'time', to_char(wall.minute, 'HH24:MI')))
               AND NOT EXISTS (SELECT FROM izvod.telegram_deliveries d
                               WHERE d.channel_id = c.id AND d.scheduled_local_minute = wall.minute)
             ORDER BY c.id LIMIT 1 FOR NO KEY UPDATE OF c SKIP LOCKED",
        )
        .bind(unix_seconds)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(channel) = channel else {
            return Ok(false);
        };
        sqlx::query(
            "UPDATE izvod.channels SET publication_checked_at =
                 date_trunc('minute', COALESCE(to_timestamp($2::bigint), transaction_timestamp())) WHERE id = $1",
        )
        .bind(channel.id)
        .bind(unix_seconds)
        .execute(&mut *tx)
        .await?;
        reserve_candidate(&mut tx, &channel).await?;
        tx.commit().await?;
        Ok(true)
    }

    pub async fn take_queued_delivery(&self) -> Result<QueuedDispatch> {
        let mut tx = self.pool.begin().await?;
        let attempt: Option<i64> = sqlx::query_scalar(
            "SELECT d.attempt_id FROM izvod.telegram_deliveries d JOIN izvod.channels c ON c.id = d.channel_id
             WHERE d.state = 'queued' ORDER BY d.attempt_id LIMIT 1
             FOR NO KEY UPDATE OF c SKIP LOCKED FOR UPDATE OF d SKIP LOCKED",
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(attempt) = attempt else {
            return Ok(QueuedDispatch::Idle);
        };
        // Read the current decision after acquiring the channel lock shared with edits and owner review.
        let next = sqlx::query_as::<_, QueuedPost>(
            "SELECT d.channel_id, d.event_id, c.post_language, c.post_style, c.post_max_characters,
                    v.content, v.owner_approved, c.auto_publish,
                    COALESCE((c.telegram_destination->>'chat_id')::bigint = d.chat_id
                        AND (c.telegram_destination->>'bot_id')::bigint = d.bot_id
                        AND c.publication_slots @> jsonb_build_array(jsonb_build_object(
                            'weekday', extract(isodow FROM d.scheduled_local_minute)::integer,
                            'time', to_char(d.scheduled_local_minute, 'HH24:MI'))), false)
                    AND NOT EXISTS (SELECT FROM izvod.event_drafts newer WHERE newer.channel_id = d.channel_id
                        AND newer.event_id = d.event_id AND newer.version > d.version) AS dispatchable
             FROM izvod.telegram_deliveries d JOIN izvod.channels c ON c.id = d.channel_id
             JOIN izvod.event_drafts v ON (v.channel_id, v.event_id, v.version) = (d.channel_id, d.event_id, d.version)
             WHERE d.attempt_id = $1",
        )
        .bind(attempt)
        .fetch_one(&mut *tx)
        .await?;
        let policy = PublicationSettings {
            format: PostFormat::new(&next.post_language, &next.post_style, next.post_max_characters)?,
            auto_publish: next.auto_publish,
        };
        let send = next.dispatchable
            && eligible(
                &mut tx,
                next.channel_id,
                next.event_id,
                &policy,
                &next.content,
                next.owner_approved,
            )
            .await?;
        let delivery: Json<Delivery> = sqlx::query_scalar(
            "UPDATE izvod.telegram_deliveries AS d SET state = $2 WHERE attempt_id = $1 RETURNING to_jsonb(d)",
        )
        .bind(attempt)
        .bind(if send { "unconfirmed" } else { "not_sent" })
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(if send {
            QueuedDispatch::Ready(PendingDelivery {
                delivery: delivery.0,
                text: next.content.0.text,
            })
        } else {
            QueuedDispatch::Discarded
        })
    }
}

async fn eligible(
    connection: &mut PgConnection,
    channel: i32,
    event: i64,
    settings: &PublicationSettings,
    draft: &Draft,
    approved: Option<bool>,
) -> Result<bool> {
    Ok(
        settings.permits_scheduled_publication(approved, draft.evidence.policy_accepted)
            && inputs_current(connection, channel, event, &settings.format, draft).await?,
    )
}

async fn reserve_candidate(connection: &mut PgConnection, channel: &DueChannel) -> Result<()> {
    let settings = PublicationSettings {
        format: PostFormat::new(&channel.post_language, &channel.post_style, channel.post_max_characters)?,
        auto_publish: channel.auto_publish,
    };
    let mut after = 0i64;
    loop {
        let candidates = sqlx::query_as::<_, (i64, i64, Json<Draft>, Option<bool>)>(
            "SELECT e.id, d.version, d.content, d.owner_approved FROM izvod.events e
             CROSS JOIN LATERAL (SELECT version, content, owner_approved FROM izvod.event_drafts
                                 WHERE channel_id = e.channel_id AND event_id = e.id
                                 ORDER BY version DESC LIMIT 1) d
             WHERE e.channel_id = $1 AND e.id > $2 AND e.merged_into IS NULL
               AND COALESCE(d.owner_approved, $3)
               AND d.content->'evidence'->'report' = e.evidence
               AND NOT EXISTS (SELECT FROM izvod.telegram_deliveries t
                               WHERE t.channel_id = e.channel_id AND t.event_id = e.id AND t.state <> 'not_sent')
             ORDER BY e.id LIMIT 16",
        )
        .bind(channel.id)
        .bind(after)
        .bind(channel.auto_publish)
        .fetch_all(&mut *connection)
        .await?;
        if candidates.is_empty() {
            return Ok(());
        }
        for (event, version, draft, approved) in candidates {
            after = event;
            if eligible(connection, channel.id, event, &settings, &draft, approved).await? {
                record_attempt(
                    connection,
                    channel.id,
                    event,
                    version,
                    &channel.telegram_destination,
                    Some(&channel.local_minute),
                )
                .await?;
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::channels::ChannelStore;
    use izvod_application::delivery::{DeliveryGuard, DeliveryStatus, DeliveryStore};
    use izvod_application::events::drafts::{DraftStore, ReviewStatus};
    use izvod_application::publication_schedule::{PublicationSchedule, WeeklySlot};
    use izvod_application::telegram::{DestinationSettings, DestinationStore};
    use jiff::Timestamp;

    use super::super::draft_fixture::{draft_fixture, draft_fixture_in};
    use super::*;
    use crate::postgres::SaveSchedule;

    async fn at(db: &Postgres, time: &str) -> Result<bool> {
        db.queue_publication_slot_at(Some(time.parse::<Timestamp>()?.as_second()))
            .await
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn weekly_slots_respect_review_policy_freshness_and_clock_changes() -> Result<()> {
        let db = Postgres::connect().await?;
        let (channel, rejected, revision) = draft_fixture(&db).await?;
        let (stale, stale_draft) = draft_fixture_in(&db, channel).await?;
        let (pending, pending_draft) = draft_fixture_in(&db, channel).await?;
        let (approved, approved_draft) = draft_fixture_in(&db, channel).await?;
        for (event, draft) in [
            (rejected, &revision),
            (stale, &stale_draft),
            (pending, &pending_draft),
            (approved, &approved_draft),
        ] {
            db.append_draft(channel, event, draft).await?;
        }
        db.review_draft(channel, rejected, 1, ReviewStatus::Rejected).await?;
        db.review_draft(channel, stale, 1, ReviewStatus::Approved).await?;
        db.review_draft(channel, approved, 1, ReviewStatus::Approved).await?;
        sqlx::query("UPDATE izvod.events SET evidence = NULL WHERE channel_id = $1 AND id = $2")
            .bind(channel)
            .bind(stale)
            .execute(&db.pool)
            .await?;
        let (second_channel, second_event, second_revision) = draft_fixture(&db).await?;
        db.append_draft(second_channel, second_event, &second_revision).await?;
        db.review_draft(second_channel, second_event, 1, ReviewStatus::Approved)
            .await?;
        let schedule = || PublicationSchedule {
            time_zone: "America/New_York".into(),
            slots: ["01:30", "02:30"]
                .map(|time| WeeklySlot {
                    weekday: 7,
                    time: time.into(),
                })
                .into(),
        };
        for channel_id in [channel, second_channel] {
            assert!(matches!(
                db.set_publication_schedule(channel_id, schedule()).await?,
                SaveSchedule::Saved(_)
            ));
            db.replace_destination(
                channel_id,
                &DestinationSettings { destination: None },
                Some(&TelegramDestination {
                    chat_id: -42,
                    bot_id: 123,
                    title: "News".into(),
                    verified_at: Timestamp::UNIX_EPOCH,
                }),
            )
            .await?;
        }
        sqlx::query(
            "INSERT INTO izvod.integration_credentials (integration, ciphertext)
                     VALUES ('telegram', 'fixture') ON CONFLICT DO NOTHING",
        )
        .execute(&db.pool)
        .await?;

        // Spring forward skips 02:30. Restarting at 03:30 must not replay it.
        assert!(!at(&db, "2026-03-08T07:30:00Z").await?);
        let fall = "2026-11-01T05:30:12Z";
        // Claim both slots while the sender is offline. Each queued attempt can be taken only once.
        assert!(at(&db, fall).await?);
        assert!(at(&db, fall).await?);
        assert!(!at(&db, fall).await?);
        let queued = db.latest_delivery(channel, approved).await?.unwrap();
        assert!(matches!(queued.status, DeliveryStatus::Queued));
        assert!(
            db.resolve_delivery(channel, approved, queued.attempt_id, None)
                .await?
                .is_none()
        );
        let (one, two) = tokio::try_join!(db.take_queued_delivery(), db.take_queued_delivery())?;
        let (QueuedDispatch::Ready(one), QueuedDispatch::Ready(two)) = (one, two) else {
            anyhow::bail!("Expected both queued posts");
        };
        assert_ne!(one.delivery.attempt_id, two.delivery.attempt_id);
        let post = if one.delivery.attempt_id == queued.attempt_id {
            one
        } else {
            two
        };
        assert_eq!(post.delivery.attempt_id, queued.attempt_id);
        assert_eq!(post.text, approved_draft.draft.text);
        assert!(matches!(db.take_queued_delivery().await?, QueuedDispatch::Idle));
        db.lock_attempt(post.delivery.attempt_id)
            .await?
            .unwrap()
            .finish(None)
            .await?;
        let settings = db.publication_settings(channel).await?.unwrap();
        db.update_publication_settings(channel, settings.format, Some(true))
            .await?;
        // Even a definite refusal consumes this local minute across both offsets.
        assert!(!at(&db, "2026-11-01T06:30:00Z").await?);
        assert!(at(&db, "2026-11-01T07:30:00Z").await?);
        let QueuedDispatch::Ready(next) = db.take_queued_delivery().await? else {
            anyhow::bail!("Expected the eligible pending draft");
        };
        assert_eq!(next.text, pending_draft.draft.text);
        assert!(db.latest_delivery(channel, pending).await?.is_some());
        assert!(db.latest_delivery(channel, rejected).await?.is_none());
        assert!(db.latest_delivery(channel, stale).await?.is_none());
        // The second channel can reserve this slot, but revoking approval while it waits must prevent sending.
        let receipt = db.latest_delivery(second_channel, second_event).await?.unwrap();
        db.resolve_delivery(second_channel, second_event, receipt.attempt_id, None)
            .await?;
        assert!(at(&db, "2026-11-01T07:30:00Z").await?);
        db.review_draft(second_channel, second_event, 1, ReviewStatus::Rejected)
            .await?;
        assert!(matches!(db.take_queued_delivery().await?, QueuedDispatch::Discarded));
        let skipped = db.latest_delivery(second_channel, second_event).await?.unwrap();
        assert!(matches!(skipped.status, DeliveryStatus::NotSent));
        assert!(matches!(db.take_queued_delivery().await?, QueuedDispatch::Idle));
        // A relink must never redirect an already queued post.
        db.set_publication_schedule(
            channel,
            PublicationSchedule {
                slots: Vec::new(),
                ..schedule()
            },
        )
        .await?;
        db.review_draft(second_channel, second_event, 1, ReviewStatus::Approved)
            .await?;
        assert!(at(&db, "2026-11-08T06:30:01Z").await?);
        let old = db.telegram_settings(second_channel).await?.unwrap();
        let changed = TelegramDestination {
            chat_id: -73,
            bot_id: 123,
            title: "Another destination".into(),
            verified_at: Timestamp::UNIX_EPOCH,
        };
        db.replace_destination(second_channel, &old, Some(&changed)).await?;
        assert!(matches!(db.take_queued_delivery().await?, QueuedDispatch::Discarded));
        let skipped = db.latest_delivery(second_channel, second_event).await?.unwrap();
        assert_eq!(skipped.chat_id, -42);
        assert!(matches!(skipped.status, DeliveryStatus::NotSent));
        Ok(())
    }
}
