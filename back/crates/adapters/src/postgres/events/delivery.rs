use anyhow::Result;
use izvod_application::delivery::{
    Delivery, DeliveryGuard, DeliveryStatus, DeliveryStore, ExpectedPublication, PendingDelivery, Reservation,
};
use izvod_application::events::drafts::Draft;
use izvod_application::telegram::TelegramDestination;
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres as Pg, Transaction};

use super::drafts::{inputs_current, settings};
use super::{Postgres, lock_channel};

type DraftForDelivery = (Json<Draft>, Option<bool>, Option<Json<TelegramDestination>>);

async fn latest(connection: &mut PgConnection, channel: i32, event: i64) -> Result<Option<Delivery>> {
    let row = sqlx::query_scalar::<_, Json<Delivery>>(
        "SELECT to_jsonb(d) FROM izvod.telegram_deliveries d
         WHERE channel_id = $1 AND event_id = $2 ORDER BY attempt_id DESC LIMIT 1",
    )
    .bind(channel)
    .bind(event)
    .fetch_optional(connection)
    .await?;
    Ok(row.map(|row| row.0))
}

impl Postgres {
    pub async fn latest_delivery(&self, channel: i32, event: i64) -> Result<Option<Delivery>> {
        latest(&mut *self.pool.acquire().await?, channel, event).await
    }

    pub async fn resolve_delivery(
        &self,
        channel: i32,
        event: i64,
        attempt: i64,
        message_id: Option<i64>,
    ) -> Result<Option<Delivery>> {
        let mut tx = self.pool.begin().await?;
        let locked = sqlx::query_scalar::<_, i64>(
            "SELECT attempt_id FROM izvod.telegram_deliveries
             WHERE channel_id = $1 AND event_id = $2 AND attempt_id = $3 AND state = 'unconfirmed'
             FOR UPDATE SKIP LOCKED",
        )
        .bind(channel)
        .bind(event)
        .bind(attempt)
        .fetch_optional(&mut *tx)
        .await?;
        match locked {
            Some(attempt) => LockedDelivery { tx, attempt }.finish(message_id).await.map(Some),
            None => Ok(None),
        }
    }
}

impl DeliveryStore for Postgres {
    type Guard = LockedDelivery;

    async fn reserve(&self, channel: i32, event: i64, expected: ExpectedPublication) -> Result<Reservation> {
        let version = expected.version;
        let mut tx = self.pool.begin().await?;
        if !lock_channel(&mut tx, channel).await? {
            return Ok(Reservation::Missing);
        }
        if let Some(previous) = latest(&mut tx, channel, event).await? {
            match previous.status {
                DeliveryStatus::Sent { .. }
                    if previous.version == version
                        && previous.chat_id == expected.chat_id
                        && previous.bot_id == expected.bot_id =>
                {
                    return Ok(Reservation::Published(previous));
                }
                DeliveryStatus::Sent { .. } => return Ok(Reservation::Conflict("Event already published")),
                DeliveryStatus::Queued => return Ok(Reservation::Conflict("Scheduled publication already queued")),
                DeliveryStatus::Unconfirmed => return Ok(Reservation::Conflict("Inspect the unconfirmed attempt")),
                DeliveryStatus::NotSent => {}
            }
        }
        let Some(current) = settings(&mut tx, channel, event).await? else {
            return Ok(Reservation::Missing);
        };
        if current.current_version == 0 {
            return Ok(Reservation::Missing);
        }
        if current.current_version != version {
            return Ok(Reservation::Conflict("Reload the latest draft"));
        }
        let (draft, approved, destination) = sqlx::query_as::<_, DraftForDelivery>(
            "SELECT d.content, d.owner_approved, c.telegram_destination FROM izvod.event_drafts d
             JOIN izvod.channels c ON c.id = d.channel_id
             WHERE d.channel_id = $1 AND d.event_id = $2 AND d.version = $3",
        )
        .bind(channel)
        .bind(event)
        .bind(version)
        .fetch_one(&mut *tx)
        .await?;
        if approved != Some(true) || !inputs_current(&mut tx, channel, event, &current.format, &draft).await? {
            return Ok(Reservation::Conflict("A current, approved draft is required"));
        }
        let Some(destination) = destination else {
            return Ok(Reservation::Conflict("Link a Telegram channel first"));
        };
        if destination.chat_id != expected.chat_id || destination.bot_id != expected.bot_id {
            return Ok(Reservation::Conflict("Reload the linked Telegram destination"));
        }
        let delivery = record_attempt(&mut tx, channel, event, version, &destination, None).await?;
        tx.commit().await?;
        Ok(Reservation::New(PendingDelivery {
            delivery,
            text: draft.0.text,
        }))
    }

    async fn lock_attempt(&self, attempt: i64) -> Result<Option<LockedDelivery>> {
        let mut tx = self.pool.begin().await?;
        let pending = sqlx::query(
            "SELECT attempt_id FROM izvod.telegram_deliveries WHERE attempt_id = $1 AND state = 'unconfirmed'
             FOR UPDATE",
        )
        .bind(attempt)
        .fetch_optional(&mut *tx)
        .await?;
        Ok(pending.map(|_| LockedDelivery { tx, attempt }))
    }
}

pub(super) async fn record_attempt(
    connection: &mut PgConnection,
    channel: i32,
    event: i64,
    version: i64,
    destination: &TelegramDestination,
    scheduled_local_minute: Option<&str>,
) -> Result<Delivery> {
    let delivery = sqlx::query_scalar::<_, Json<Delivery>>(
        "INSERT INTO izvod.telegram_deliveries AS d
             (channel_id, event_id, version, chat_id, bot_id, scheduled_local_minute, state)
         VALUES ($1, $2, $3, $4, $5, $6::text::timestamp,
                 CASE WHEN $6::text IS NULL THEN 'unconfirmed' ELSE 'queued' END) RETURNING to_jsonb(d)",
    )
    .bind(channel)
    .bind(event)
    .bind(version)
    .bind(destination.chat_id)
    .bind(destination.bot_id)
    .bind(scheduled_local_minute)
    .fetch_one(connection)
    .await?;
    Ok(delivery.0)
}

pub struct LockedDelivery {
    tx: Transaction<'static, Pg>,
    attempt: i64,
}

impl DeliveryGuard for LockedDelivery {
    async fn finish(mut self, message_id: Option<i64>) -> Result<Delivery> {
        let row = sqlx::query_scalar::<_, Json<Delivery>>(
            "UPDATE izvod.telegram_deliveries AS d SET state = $2, message_id = $3
             WHERE attempt_id = $1 RETURNING to_jsonb(d)",
        )
        .bind(self.attempt)
        .bind(if message_id.is_some() { "sent" } else { "not_sent" })
        .bind(message_id)
        .fetch_one(&mut *self.tx)
        .await?;
        self.tx.commit().await?;
        Ok(row.0)
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::events::drafts::{DraftStore, ReviewStatus};
    use izvod_application::telegram::{DestinationSettings, DestinationStore};
    use jiff::Timestamp;

    use super::super::draft_fixture::draft_fixture;
    use super::*;

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn only_one_attempt_can_send_and_uncertain_attempts_require_resolution() -> Result<()> {
        let db = Postgres::connect().await?;
        let (channel, event, revision) = draft_fixture(&db).await?;
        db.append_draft(channel, event, &revision).await?;
        let destination = TelegramDestination {
            chat_id: -42,
            bot_id: 123,
            title: "News".into(),
            verified_at: Timestamp::UNIX_EPOCH,
        };
        db.replace_destination(channel, &DestinationSettings { destination: None }, Some(&destination))
            .await?;
        let expected = ExpectedPublication {
            version: 1,
            chat_id: destination.chat_id,
            bot_id: destination.bot_id,
        };
        assert!(matches!(
            db.reserve(channel, event, expected).await?,
            Reservation::Conflict(_)
        ));
        db.review_draft(channel, event, 1, ReviewStatus::Approved).await?;
        for stale in [
            ExpectedPublication {
                chat_id: -99,
                ..expected
            },
            ExpectedPublication { bot_id: 99, ..expected },
        ] {
            assert!(matches!(
                db.reserve(channel, event, stale).await?,
                Reservation::Conflict(_)
            ));
            assert!(db.latest_delivery(channel, event).await?.is_none());
        }
        let (first, second) = tokio::try_join!(
            db.reserve(channel, event, expected),
            db.reserve(channel, event, expected)
        )?;
        let (receipt, text) = match (first, second) {
            (Reservation::New(PendingDelivery { delivery, text }), Reservation::Conflict(_))
            | (Reservation::Conflict(_), Reservation::New(PendingDelivery { delivery, text })) => (delivery, text),
            _ => anyhow::bail!("Exactly one request must acquire the attempt"),
        };
        assert_eq!(text, revision.draft.text);
        let guard = db.lock_attempt(receipt.attempt_id).await?.unwrap();
        assert!(
            db.resolve_delivery(channel, event, receipt.attempt_id, None)
                .await?
                .is_none()
        );
        guard.tx.rollback().await?;
        assert!(matches!(
            db.reserve(channel, event, expected).await?,
            Reservation::Conflict(_)
        ));
        assert!(
            db.resolve_delivery(-1, event, receipt.attempt_id, None)
                .await?
                .is_none()
        );
        assert!(
            db.resolve_delivery(channel, event, receipt.attempt_id, None)
                .await?
                .is_some()
        );
        assert!(db.lock_attempt(receipt.attempt_id).await?.is_none());
        let Reservation::New(PendingDelivery { delivery, .. }) = db.reserve(channel, event, expected).await? else {
            anyhow::bail!("A confirmed non-delivery permits a new attempt");
        };
        assert_ne!(delivery.attempt_id, receipt.attempt_id);
        let sent = db
            .resolve_delivery(channel, event, delivery.attempt_id, Some(9))
            .await?
            .unwrap();
        assert!(matches!(sent.status, DeliveryStatus::Sent { message_id: 9 }));
        assert!(db.lock_attempt(delivery.attempt_id).await?.is_none());
        assert!(matches!(
            db.reserve(channel, event, expected).await?,
            Reservation::Published(_)
        ));
        let other = ExpectedPublication { version: 2, ..expected };
        assert!(matches!(
            db.reserve(channel, event, other).await?,
            Reservation::Conflict(_)
        ));
        Ok(())
    }
}
