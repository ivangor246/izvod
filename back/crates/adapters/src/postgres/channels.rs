use anyhow::{Context, Result};
use izvod_application::channels::ChannelStore;
use izvod_domain::channels::{Channel, ChannelSettings};
use izvod_domain::publication_settings::PublicationSettings;

use super::Postgres;

type ChannelRow = (i32, String, String);

impl ChannelStore for Postgres {
    async fn insert_channel(&self, settings: ChannelSettings) -> Result<Channel> {
        let id = sqlx::query_scalar("INSERT INTO izvod.channels (name, topic) VALUES ($1, $2) RETURNING id")
            .bind(settings.name())
            .bind(settings.topic())
            .fetch_one(&self.pool)
            .await
            .context("Could not create channel")?;
        Ok(Channel { id, settings })
    }

    async fn list_channels(&self) -> Result<Vec<Channel>> {
        let rows = sqlx::query_as::<_, ChannelRow>("SELECT id, name, topic FROM izvod.channels ORDER BY id")
            .fetch_all(&self.pool)
            .await
            .context("Could not load channels")?;

        rows.into_iter().map(decode_channel).collect()
    }

    async fn find_channel(&self, id: i32) -> Result<Option<Channel>> {
        let row = sqlx::query_as::<_, ChannelRow>("SELECT id, name, topic FROM izvod.channels WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .context("Could not load channel")?;

        row.map(decode_channel).transpose()
    }

    async fn update_channel(&self, id: i32, settings: ChannelSettings) -> Result<Option<Channel>> {
        let id = sqlx::query_scalar("UPDATE izvod.channels SET name = $2, topic = $3 WHERE id = $1 RETURNING id")
            .bind(id)
            .bind(settings.name())
            .bind(settings.topic())
            .fetch_optional(&self.pool)
            .await
            .context("Could not update channel")?;

        Ok(id.map(|id| Channel { id, settings }))
    }

    async fn publication_settings(&self, id: i32) -> Result<Option<PublicationSettings>> {
        let row = sqlx::query_as::<_, (String, String, i32)>(
            "SELECT post_language, post_style, post_max_characters FROM izvod.channels WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .context("Could not load publication settings")?;

        row.map(|(language, style, max_characters)| {
            PublicationSettings::new(&language, &style, max_characters).context("Invalid stored publication settings")
        })
        .transpose()
    }

    async fn update_publication_settings(
        &self,
        id: i32,
        settings: PublicationSettings,
    ) -> Result<Option<PublicationSettings>> {
        let result = sqlx::query(
            "UPDATE izvod.channels SET post_language = $2, post_style = $3, post_max_characters = $4 WHERE id = $1",
        )
        .bind(id)
        .bind(settings.language())
        .bind(settings.style())
        .bind(settings.max_characters())
        .execute(&self.pool)
        .await
        .context("Could not update publication settings")?;
        Ok((result.rows_affected() == 1).then_some(settings))
    }
}

fn decode_channel((id, name, topic): ChannelRow) -> Result<Channel> {
    let settings = ChannelSettings::new(&name, &topic).context("Invalid stored channel settings")?;
    Ok(Channel { id, settings })
}
