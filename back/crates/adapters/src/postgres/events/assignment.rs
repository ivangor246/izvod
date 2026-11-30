use anyhow::Result;
use izvod_application::events::assignment::{
    Assignment, AssignmentStore, Candidate, Decision, MAX_CANDIDATES, MaterialEvent,
};
use sqlx::PgConnection;

use super::{Postgres, create_event, lock_channel};

async fn candidates(connection: &mut PgConnection, channel_id: i32, material_id: i64) -> Result<Vec<Candidate>> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(include_str!("candidates.sql"))
        .bind(channel_id)
        .bind(material_id)
        .bind(MAX_CANDIDATES as i64)
        .fetch_all(connection)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(event_id, material_id)| Candidate { event_id, material_id })
        .collect())
}

async fn material_event(connection: &mut PgConnection, channel_id: i32, material_id: i64) -> Result<MaterialEvent> {
    let row =
        sqlx::query_scalar::<_, Option<i64>>("SELECT event_id FROM izvod.materials WHERE channel_id = $1 AND id = $2")
            .bind(channel_id)
            .bind(material_id)
            .fetch_optional(connection)
            .await?;
    Ok(match row {
        None => MaterialEvent::Missing,
        Some(Some(id)) => MaterialEvent::Assigned(id),
        Some(None) => MaterialEvent::Unassigned,
    })
}

impl AssignmentStore for Postgres {
    async fn material_event(&self, channel_id: i32, material_id: i64) -> Result<MaterialEvent> {
        material_event(&mut *self.pool.acquire().await?, channel_id, material_id).await
    }

    async fn candidates(&self, channel_id: i32, material_id: i64) -> Result<Vec<Candidate>> {
        candidates(&mut *self.pool.acquire().await?, channel_id, material_id).await
    }

    async fn assign(&self, channel_id: i32, material_id: i64, decision: Decision<'_>) -> Result<Assignment> {
        let mut tx = self.pool.begin().await?;
        if !lock_channel(&mut tx, channel_id).await? {
            return Ok(Assignment::Missing);
        }
        let result = assign_locked(&mut tx, channel_id, material_id, decision).await?;
        tx.commit().await?;
        Ok(result)
    }
}

pub(super) async fn assign_locked(
    connection: &mut PgConnection,
    channel_id: i32,
    material_id: i64,
    decision: Decision<'_>,
) -> Result<Assignment> {
    if let Decision::Reviewed(id) = decision {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM izvod.events WHERE channel_id = $1 AND id = $2 AND merged_into IS NULL)",
        )
        .bind(channel_id)
        .bind(id)
        .fetch_one(&mut *connection)
        .await?;
        if !exists {
            return Ok(Assignment::Missing);
        }
    }
    match material_event(connection, channel_id, material_id).await? {
        MaterialEvent::Missing => return Ok(Assignment::Missing),
        MaterialEvent::Assigned(id) => {
            return Ok(match decision {
                Decision::Reviewed(requested) if requested != id => Assignment::Conflict,
                _ => Assignment::Assigned(id),
            });
        }
        MaterialEvent::Unassigned => {}
    }
    let id = match decision {
        Decision::Reviewed(id) => id,
        Decision::Compared {
            matching_event_ids,
            candidates: expected,
        } => {
            if candidates(connection, channel_id, material_id).await? != expected {
                return Ok(Assignment::Conflict);
            }
            if !matching_event_ids
                .iter()
                .all(|id| expected.iter().any(|candidate| candidate.event_id == *id))
            {
                return Ok(Assignment::Conflict);
            }
            match matching_event_ids {
                [] => create_event(connection, channel_id).await?,
                [id] => *id,
                ids => {
                    sqlx::query(
                        "UPDATE izvod.materials SET classification_review_required = true, matching_event_ids = $3,
                                classification_available_at = NULL WHERE channel_id = $1 AND id = $2",
                    )
                    .bind(channel_id)
                    .bind(material_id)
                    .bind(ids)
                    .execute(&mut *connection)
                    .await?;
                    return Ok(Assignment::Ambiguous(ids.to_vec()));
                }
            }
        }
    };
    sqlx::query(
        "UPDATE izvod.materials SET event_id = $1, classification_available_at = NULL,
                classification_review_required = false, matching_event_ids = '{}' WHERE channel_id = $2 AND id = $3",
    )
    .bind(id)
    .bind(channel_id)
    .bind(material_id)
    .execute(&mut *connection)
    .await?;
    Ok(Assignment::Assigned(id))
}

#[cfg(test)]
mod tests {
    use izvod_application::channels::ChannelStore;
    use izvod_application::events::assignment::classify;
    use izvod_application::events::{
        EventGrouper, EventGrouping, EventMaterial, EventStore, ReviewedGroups, SaveEvents,
    };
    use izvod_application::materials::MaterialReader;
    use izvod_application::model_settings::{ModelError, ModelSelection};
    use izvod_domain::channels::ChannelSettings;

    use super::*;

    struct NoModelCall;

    impl EventGrouper for NoModelCall {
        async fn group(&self, _: &ModelSelection, _: Vec<EventMaterial>) -> Result<EventGrouping, ModelError> {
            panic!("First-time creation and replay must not contact the model");
        }
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn concurrent_membership_changes_preserve_owner_decisions() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("News", "Space")?).await?.id;
        let other = db.insert_channel(ChannelSettings::new("Other", "Art")?).await?.id;
        let mut ids: Vec<i64> = sqlx::query_scalar(
            "INSERT INTO izvod.materials (channel_id, article_url, url_digest)
             SELECT $1, url, sha256(convert_to(url, 'UTF8')) FROM
                (SELECT 'https://example.org/' || n AS url FROM generate_series(1, 11) n) urls
             RETURNING id",
        )
        .bind(channel)
        .fetch_all(&db.pool)
        .await?;
        ids.sort_unstable();
        let Assignment::Assigned(first) = classify(&db, &NoModelCall, channel, ids[0]).await.unwrap() else {
            anyhow::bail!("Expected the first event");
        };
        assert_eq!(
            classify(&db, &NoModelCall, channel, ids[0]).await.unwrap(),
            Assignment::Assigned(first)
        );
        let initial = db.candidates(channel, ids[2]).await?;
        let batch = ReviewedGroups::new(vec![vec![ids[1]]]).unwrap();
        let SaveEvents::Saved { events, .. } = db.save_events(channel, &batch).await? else {
            anyhow::bail!("Expected the second event");
        };
        let second = events[0].id;
        let stale = Decision::Compared {
            matching_event_ids: &[],
            candidates: &initial,
        };
        assert_eq!(db.assign(channel, ids[2], stale).await?, Assignment::Conflict);

        let current = db.candidates(channel, ids[2]).await?;
        let ambiguous = Decision::Compared {
            matching_event_ids: &[second, first],
            candidates: &current,
        };
        assert_eq!(
            db.assign(channel, ids[4], ambiguous).await?,
            Assignment::Ambiguous(vec![second, first])
        );
        let accepted = Decision::Compared {
            matching_event_ids: &[first],
            candidates: &current,
        };
        assert_eq!(db.assign(channel, ids[2], accepted).await?, Assignment::Assigned(first));
        let stale = Decision::Compared {
            matching_event_ids: &[first],
            candidates: &current,
        };
        assert_eq!(db.assign(channel, ids[4], stale).await?, Assignment::Conflict);
        let pending = db.find_material(channel, ids[4]).await?.unwrap().summary;
        assert_eq!(pending.matching_event_ids, [second, first]);
        let (a, b) = tokio::try_join!(
            db.assign(channel, ids[3], Decision::Reviewed(first)),
            db.assign(channel, ids[3], Decision::Reviewed(second)),
        )?;
        assert!(matches!(
            (a, b),
            (Assignment::Assigned(_), Assignment::Conflict) | (Assignment::Conflict, Assignment::Assigned(_))
        ));
        let winner = classify(&db, &NoModelCall, channel, ids[3]).await.unwrap();
        let outdated = Decision::Compared {
            matching_event_ids: &[],
            candidates: &initial,
        };
        assert_eq!(db.assign(channel, ids[3], outdated).await?, winner);
        assert_eq!(
            db.assign(other, ids[3], Decision::Reviewed(first)).await?,
            Assignment::Missing
        );

        let groups = ids[4..].iter().map(|id| vec![*id]).collect();
        let batch = ReviewedGroups::new(groups).unwrap();
        db.save_events(channel, &batch).await?;
        let reviewed = db.find_material(channel, ids[4]).await?.unwrap().summary;
        assert!(reviewed.matching_event_ids.is_empty());
        let recent = db.candidates(channel, ids[2]).await?;
        assert_eq!(recent.len(), MAX_CANDIDATES);
        assert_eq!(
            recent.iter().map(|c| c.material_id).collect::<Vec<_>>(),
            ids[4..].iter().rev().copied().collect::<Vec<_>>()
        );
        sqlx::query("UPDATE izvod.materials SET title = 'Observatory detects signs of liquid water' WHERE id = $1")
            .bind(ids[0])
            .execute(&db.pool)
            .await?;
        let incoming: i64 = sqlx::query_scalar(
            "INSERT INTO izvod.materials (channel_id, article_url, url_digest, body) VALUES
             ($1, 'https://example.net/story', sha256('https://example.net/story'::bytea),
              '<title>Observatory detects signs of liquid water on Mars</title>') RETURNING id",
        )
        .bind(channel)
        .fetch_one(&db.pool)
        .await?;
        let from_archive = db.candidates(channel, incoming).await?;
        assert_eq!(
            from_archive[0],
            Candidate {
                event_id: first,
                material_id: ids[0]
            }
        );
        assert_eq!(from_archive.len(), MAX_CANDIDATES);
        sqlx::query(
            "INSERT INTO izvod.materials (channel_id,event_id,article_url,url_digest,title)
             SELECT $1,$2,url,sha256(convert_to(url,'UTF8')),'Observatory detects signs of liquid water on Mars again'
             FROM (SELECT 'https://example.org/wire/' || n AS url FROM generate_series(1,9) n) copies",
        )
        .bind(channel)
        .bind(first)
        .execute(&db.pool)
        .await?;
        sqlx::query("UPDATE izvod.materials SET title = 'Observatory detects signs of water on Mars' WHERE id = $1")
            .bind(ids[1])
            .execute(&db.pool)
            .await?;
        let candidates = db.candidates(channel, incoming).await?;
        assert_eq!(candidates[0].event_id, first);
        assert_eq!(candidates[1].event_id, second);
        Ok(())
    }
}
