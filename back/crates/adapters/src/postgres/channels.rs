use anyhow::{Context, Result};
use izvod_application::channels::ChannelStore;
use izvod_domain::channels::{Channel, ChannelSettings};

use super::Postgres;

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
        let rows = sqlx::query_as::<_, (i32, String, String)>("SELECT id, name, topic FROM izvod.channels ORDER BY id")
            .fetch_all(&self.pool)
            .await
            .context("Could not load channels")?;

        rows.into_iter()
            .map(|(id, name, topic)| {
                let settings = ChannelSettings::new(&name, &topic).context("Invalid stored channel settings")?;
                Ok(Channel { id, settings })
            })
            .collect()
    }
}
