use anyhow::{Context, Result};
use izvod_application::events::{EventMaterial, EventMaterialReader};
use jiff::Timestamp;
use sqlx::Row;

use super::Postgres;

impl EventMaterialReader for Postgres {
    async fn event_materials(&self, channel_id: i32, ids: &[i64]) -> Result<Vec<EventMaterial>> {
        let rows = sqlx::query(
            "SELECT id, title, body, (extract(epoch FROM published_at) * 1000000)::bigint AS published_us
             FROM izvod.materials WHERE channel_id = $1 AND id = ANY($2) ORDER BY id",
        )
        .bind(channel_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await
        .context("Could not load materials for event grouping")?;
        rows.into_iter()
            .map(|row| {
                let published: Option<i64> = row.try_get("published_us")?;
                Ok(EventMaterial {
                    id: row.try_get("id")?,
                    title: row.try_get("title")?,
                    body: row.try_get("body")?,
                    published_at: published.map(Timestamp::from_microsecond).transpose()?,
                })
            })
            .collect()
    }
}
