use anyhow::{Context, Result};
use izvod_application::telegram::{DestinationSettings, DestinationStore, TelegramDestination};
use sqlx::types::Json;

use super::Postgres;

impl DestinationStore for Postgres {
    async fn telegram_settings(&self, channel: i32) -> Result<Option<DestinationSettings>> {
        let row = sqlx::query_scalar::<_, Option<Json<TelegramDestination>>>(
            "SELECT telegram_destination FROM izvod.channels WHERE id = $1",
        )
        .bind(channel)
        .fetch_optional(&self.pool)
        .await
        .context("Could not read Telegram destination")?;
        Ok(row.map(|destination| DestinationSettings {
            destination: destination.map(|v| v.0),
        }))
    }

    async fn replace_destination(
        &self,
        channel: i32,
        expected: &DestinationSettings,
        destination: Option<&TelegramDestination>,
    ) -> Result<bool> {
        let updated = sqlx::query(
            "UPDATE izvod.channels SET telegram_destination = $3
             WHERE id = $1 AND telegram_destination IS NOT DISTINCT FROM $2::jsonb",
        )
        .bind(channel)
        .bind(expected.destination.as_ref().map(Json))
        .bind(destination.map(Json))
        .execute(&self.pool)
        .await
        .context("Could not update Telegram destination")?;
        Ok(updated.rows_affected() == 1)
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::channels::ChannelStore;
    use izvod_application::telegram::{ChatReference, DestinationError, TelegramVerifier, set_destination};
    use izvod_domain::channels::ChannelSettings;
    use jiff::Timestamp;

    use super::*;

    struct Verifier;

    impl TelegramVerifier for Verifier {
        async fn verify(&self, chat: &ChatReference) -> Result<TelegramDestination, DestinationError> {
            match chat {
                ChatReference::Id(-42) => Ok(TelegramDestination {
                    chat_id: -42,
                    title: "News".into(),
                    bot_id: 123,
                    verified_at: Timestamp::UNIX_EPOCH,
                }),
                _ => Err(DestinationError::CannotPost),
            }
        }
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn links_are_channel_scoped_and_failed_or_stale_changes_preserve_the_destination() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("News", "Space")?).await?.id;
        let other = db.insert_channel(ChannelSettings::new("Books", "Art")?).await?.id;
        let empty = db.telegram_settings(channel).await?.unwrap();
        assert!(empty.destination.is_none());
        let saved = set_destination(&db, &Verifier, channel, Some(&ChatReference::Id(-42)))
            .await
            .unwrap();
        assert!(matches!(
            set_destination(&db, &Verifier, channel, Some(&ChatReference::Id(-17))).await,
            Err(DestinationError::CannotPost)
        ));
        assert!(!db.replace_destination(channel, &empty, None).await?);
        assert_eq!(
            db.telegram_settings(channel).await?.unwrap().destination,
            saved.destination
        );
        assert!(db.telegram_settings(other).await?.unwrap().destination.is_none());
        set_destination(&db, &Verifier, channel, None).await.unwrap();
        assert!(db.telegram_settings(channel).await?.unwrap().destination.is_none());
        assert!(matches!(
            set_destination(&db, &Verifier, -1, None).await,
            Err(DestinationError::MissingChannel)
        ));
        Ok(())
    }
}
