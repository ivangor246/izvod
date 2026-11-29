use anyhow::Result;
use izvod_application::delivery::PendingDelivery;
use izvod_application::events::drafts::Draft;
use izvod_application::telegram::TelegramDestination;
use izvod_domain::publication_settings::{PostFormat, PublicationSettings};
use sqlx::PgConnection;
use sqlx::types::Json;

use super::Postgres;
use super::delivery::record_attempt;
use super::drafts::inputs_current;

pub enum SlotCheck {
    Idle,
    Empty,
    Reserved(PendingDelivery),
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
    pub async fn claim_publication_slot(&self) -> Result<SlotCheck> {
        self.claim_publication_slot_at(None).await
    }

    async fn claim_publication_slot_at(&self, unix_seconds: Option<i64>) -> Result<SlotCheck> {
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
            return Ok(SlotCheck::Idle);
        };
        sqlx::query(
            "UPDATE izvod.channels SET publication_checked_at =
                 date_trunc('minute', COALESCE(to_timestamp($2::bigint), transaction_timestamp())) WHERE id = $1",
        )
        .bind(channel.id)
        .bind(unix_seconds)
        .execute(&mut *tx)
        .await?;
        let pending = reserve_candidate(&mut tx, &channel).await?;
        tx.commit().await?;
        Ok(pending.map_or(SlotCheck::Empty, SlotCheck::Reserved))
    }
}

async fn reserve_candidate(connection: &mut PgConnection, channel: &DueChannel) -> Result<Option<PendingDelivery>> {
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
             WHERE e.channel_id = $1 AND e.id > $2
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
            return Ok(None);
        }
        for (event, version, draft, approved) in candidates {
            after = event;
            if settings.permits_scheduled_publication(approved, draft.evidence.policy_accepted)
                && inputs_current(connection, channel.id, event, &settings.format, &draft).await?
            {
                let pending = record_attempt(
                    connection,
                    channel.id,
                    event,
                    version,
                    &channel.telegram_destination,
                    draft.0.text,
                    Some(&channel.local_minute),
                )
                .await?;
                return Ok(Some(pending));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::channels::ChannelStore;
    use izvod_application::delivery::{DeliveryGuard, DeliveryStore};
    use izvod_application::events::drafts::{DraftStore, ReviewStatus};
    use izvod_application::publication_schedule::{PublicationSchedule, WeeklySlot};
    use izvod_application::telegram::{DestinationSettings, DestinationStore};
    use jiff::Timestamp;

    use super::super::draft_fixture::{draft_fixture, draft_fixture_in};
    use super::*;
    use crate::postgres::SaveSchedule;

    async fn at(db: &Postgres, time: &str) -> Result<SlotCheck> {
        db.claim_publication_slot_at(Some(time.parse::<Timestamp>()?.as_second()))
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
        let schedule = PublicationSchedule {
            time_zone: "America/New_York".into(),
            slots: ["01:30", "02:30"]
                .map(|time| WeeklySlot {
                    weekday: 7,
                    time: time.into(),
                })
                .into(),
        };
        assert!(matches!(
            db.set_publication_schedule(channel, schedule).await?,
            SaveSchedule::Saved(_)
        ));
        db.replace_destination(
            channel,
            &DestinationSettings { destination: None },
            Some(&TelegramDestination {
                chat_id: -42,
                bot_id: 123,
                title: "News".into(),
                verified_at: Timestamp::UNIX_EPOCH,
            }),
        )
        .await?;
        sqlx::query(
            "INSERT INTO izvod.integration_credentials (integration, ciphertext)
                     VALUES ('telegram', 'fixture') ON CONFLICT DO NOTHING",
        )
        .execute(&db.pool)
        .await?;

        // Spring forward skips 02:30. Restarting at 03:30 must not replay it.
        assert!(matches!(at(&db, "2026-03-08T07:30:00Z").await?, SlotCheck::Idle));
        let fall = "2026-11-01T05:30:12Z";
        let (a, b) = tokio::try_join!(at(&db, fall), at(&db, fall))?;
        let post = match (a, b) {
            (SlotCheck::Reserved(p), SlotCheck::Idle) | (SlotCheck::Idle, SlotCheck::Reserved(p)) => p,
            _ => anyhow::bail!("Only one worker can claim the first 01:30"),
        };
        assert_eq!(post.text, approved_draft.draft.text);
        db.lock_attempt(post.delivery.attempt_id)
            .await?
            .unwrap()
            .finish(None)
            .await?;
        let settings = db.publication_settings(channel).await?.unwrap();
        db.update_publication_settings(channel, settings.format, Some(true))
            .await?;
        // Even a definite refusal consumes this local minute across both offsets.
        assert!(matches!(at(&db, "2026-11-01T06:30:00Z").await?, SlotCheck::Idle));
        let SlotCheck::Reserved(next) = at(&db, "2026-11-01T07:30:00Z").await? else {
            anyhow::bail!("Expected the eligible pending draft at 02:30");
        };
        assert_eq!(next.text, pending_draft.draft.text);
        assert!(db.latest_delivery(channel, pending).await?.is_some());
        assert!(db.latest_delivery(channel, rejected).await?.is_none());
        assert!(db.latest_delivery(channel, stale).await?.is_none());
        Ok(())
    }
}
