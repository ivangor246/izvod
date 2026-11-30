mod assignment;
mod delivery;
#[cfg(test)]
mod draft_fixture;
mod drafts;
mod evidence;
mod listing;
mod merge;
mod preparation;
mod scheduled;
mod scheduled_delivery;

pub use preparation::PreparationLease;
pub use scheduled_delivery::QueuedDispatch;

pub use scheduled::ClassificationLease;

use std::collections::HashMap;

use anyhow::{Context, Result};
use izvod_application::events::{
    EventMaterial, EventMaterialReader, EventStore, ReviewedGroups, SaveEvents, SavedEvent,
};
use jiff::Timestamp;
use sqlx::{PgConnection, Row};

use super::Postgres;

const EVENT_MEMBERS: &str = "SELECT id FROM izvod.materials WHERE channel_id = $1 AND event_id = $2 ORDER BY id";

// Serialize membership changes for one channel. Model requests run before this lock is taken.
async fn lock_channel(connection: &mut PgConnection, channel_id: i32) -> Result<bool> {
    let row = sqlx::query("SELECT id FROM izvod.channels WHERE id = $1 FOR NO KEY UPDATE")
        .bind(channel_id)
        .fetch_optional(connection)
        .await?;
    Ok(row.is_some())
}

async fn create_event(connection: &mut PgConnection, channel_id: i32) -> Result<i64> {
    Ok(
        sqlx::query_scalar("INSERT INTO izvod.events (channel_id) VALUES ($1) RETURNING id")
            .bind(channel_id)
            .fetch_one(connection)
            .await?,
    )
}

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

impl EventStore for Postgres {
    async fn save_events(&self, channel_id: i32, groups: &ReviewedGroups) -> Result<SaveEvents> {
        let ids: Vec<_> = groups.groups().iter().flatten().copied().collect();
        let mut tx = self.pool.begin().await?;
        if !lock_channel(&mut tx, channel_id).await? {
            return Ok(SaveEvents::MissingMaterial);
        }
        let rows = sqlx::query_as::<_, (i64, Option<i64>)>(
            "SELECT id, event_id FROM izvod.materials WHERE channel_id = $1 AND id = ANY($2)
             ORDER BY id FOR NO KEY UPDATE",
        )
        .bind(channel_id)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await?;
        if rows.len() != ids.len() {
            return Ok(SaveEvents::MissingMaterial);
        }
        let assigned: HashMap<_, _> = rows.into_iter().collect();
        let mut events = Vec::with_capacity(groups.groups().len());
        let mut created = false;
        for group in groups.groups() {
            let existing = group.iter().find_map(|id| assigned[id]);
            let id = if let Some(id) = existing {
                let members: Vec<i64> = sqlx::query_scalar(EVENT_MEMBERS)
                    .bind(channel_id)
                    .bind(id)
                    .fetch_all(&mut *tx)
                    .await?;
                if members != *group {
                    return Ok(SaveEvents::MembershipConflict);
                }
                id
            } else {
                let id = create_event(&mut tx, channel_id).await?;
                sqlx::query(
                    "UPDATE izvod.materials SET event_id = $1, classification_available_at = NULL,
                        classification_review_required = false, matching_event_ids = '{}'
                     WHERE channel_id = $2 AND id = ANY($3)",
                )
                .bind(id)
                .bind(channel_id)
                .bind(group)
                .execute(&mut *tx)
                .await?;
                created = true;
                id
            };
            events.push(SavedEvent {
                id,
                merged_into: None,
                material_ids: group.clone(),
            });
        }
        tx.commit().await?;
        Ok(SaveEvents::Saved { events, created })
    }

    async fn find_event(&self, channel_id: i32, event_id: i64) -> Result<Option<SavedEvent>> {
        let row: Option<(Option<i64>, Vec<i64>)> = sqlx::query_as(
            "SELECT merged_into, ARRAY(SELECT id FROM izvod.materials WHERE channel_id = $1 AND event_id = $2
                                       ORDER BY id) FROM izvod.events WHERE channel_id = $1 AND id = $2",
        )
        .bind(channel_id)
        .bind(event_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(merged_into, material_ids)| SavedEvent {
            id: event_id,
            material_ids,
            merged_into,
        }))
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::channels::ChannelStore;
    use izvod_domain::channels::ChannelSettings;

    use super::*;

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn event_batches_are_atomic_scoped_and_repeatable() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("News", "Space")?).await?.id;
        let other = db.insert_channel(ChannelSettings::new("Other", "Art")?).await?.id;
        let mut ids: Vec<i64> = sqlx::query_scalar(
            "INSERT INTO izvod.materials (channel_id, article_url, url_digest)
             SELECT $1, url, sha256(convert_to(url, 'UTF8'))
             FROM unnest(ARRAY['https://news.example/a','https://news.example/b','https://news.example/c']) AS url
             RETURNING id",
        )
        .bind(channel)
        .fetch_all(&db.pool)
        .await?;
        ids.sort_unstable();
        let group = ReviewedGroups::new(vec![ids[1..].to_vec()]).unwrap();
        let (a, b) = tokio::try_join!(db.save_events(channel, &group), db.save_events(channel, &group))?;
        let (
            SaveEvents::Saved {
                events: first,
                created: a,
            },
            SaveEvents::Saved {
                events: second,
                created: b,
            },
        ) = (a, b)
        else {
            anyhow::bail!("Both saves should succeed");
        };
        assert_ne!(a, b);
        assert_eq!(first, second);
        assert_eq!(first[0].material_ids, ids[1..]);
        assert_eq!(db.find_event(channel, first[0].id).await?.unwrap(), first[0]);
        assert!(db.find_event(other, first[0].id).await?.is_none());
        assert!(matches!(
            db.save_events(other, &group).await?,
            SaveEvents::MissingMaterial
        ));

        let conflict = ReviewedGroups::new(vec![vec![ids[0]], vec![ids[1]]]).unwrap();
        assert!(matches!(
            db.save_events(channel, &conflict).await?,
            SaveEvents::MembershipConflict
        ));
        let mixed = ReviewedGroups::new(vec![vec![ids[0]], ids[1..].to_vec()]).unwrap();
        let SaveEvents::Saved { created: true, events } = db.save_events(channel, &mixed).await? else {
            anyhow::bail!("The rolled-back group should be created on retry");
        };
        assert_eq!(events[1], first[0]);
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM izvod.events WHERE channel_id = $1")
            .bind(channel)
            .fetch_one(&db.pool)
            .await?;
        assert_eq!(count, 2);
        Ok(())
    }
}
