use anyhow::Result;
use izvod_application::events::drafts::{Draft, DraftSettings, DraftStore, DraftVersion, ReviewOutcome, ReviewStatus};
use izvod_domain::publication_settings::PostFormat;
use sqlx::PgConnection;
use sqlx::types::Json;

use super::evidence::read_evidence;
use super::{Postgres, lock_channel};

async fn settings(connection: &mut PgConnection, channel: i32, event: i64) -> Result<Option<DraftSettings>> {
    let row = sqlx::query_as::<_, (String, String, i32, i64)>(
        "SELECT c.post_language, c.post_style, c.post_max_characters,
                COALESCE((SELECT max(version) FROM izvod.event_drafts WHERE channel_id = $1 AND event_id = $2), 0)
         FROM izvod.events e JOIN izvod.channels c ON c.id = e.channel_id WHERE e.channel_id = $1 AND e.id = $2",
    )
    .bind(channel)
    .bind(event)
    .fetch_optional(connection)
    .await?;
    row.map(|(language, style, limit, current_version)| {
        Ok(DraftSettings {
            format: PostFormat::new(&language, &style, limit)?,
            current_version,
        })
    })
    .transpose()
}

async fn inputs_current(
    connection: &mut PgConnection,
    channel: i32,
    event: i64,
    format: &PostFormat,
    draft: &Draft,
) -> Result<bool> {
    Ok(format.language() == draft.language
        && format.style() == draft.style
        && format.max_characters() == draft.max_characters
        && read_evidence(connection, channel, event).await?.as_ref() == Some(&draft.evidence))
}

impl DraftStore for Postgres {
    async fn draft_settings(&self, channel: i32, event: i64) -> Result<Option<DraftSettings>> {
        settings(&mut *self.pool.acquire().await?, channel, event).await
    }

    async fn append_draft(&self, channel: i32, event: i64, version: &DraftVersion) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        if !lock_channel(&mut tx, channel).await? {
            return Ok(false);
        }
        let Some(current) = settings(&mut tx, channel, event).await? else {
            return Ok(false);
        };
        let draft = &version.draft;
        if current.current_version.checked_add(1) != Some(version.version)
            || !inputs_current(&mut tx, channel, event, &current.format, draft).await?
        {
            return Ok(false);
        }
        sqlx::query("INSERT INTO izvod.event_drafts (channel_id, event_id, version, content) VALUES ($1, $2, $3, $4)")
            .bind(channel)
            .bind(event)
            .bind(version.version)
            .bind(Json(draft))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn review_draft(
        &self,
        channel: i32,
        event: i64,
        expected_version: i64,
        status: ReviewStatus,
    ) -> Result<ReviewOutcome> {
        let mut tx = self.pool.begin().await?;
        if !lock_channel(&mut tx, channel).await? {
            return Ok(ReviewOutcome::Missing);
        }
        let Some(current) = settings(&mut tx, channel, event).await? else {
            return Ok(ReviewOutcome::Missing);
        };
        if current.current_version == 0 {
            return Ok(ReviewOutcome::Missing);
        }
        if current.current_version != expected_version {
            return Ok(ReviewOutcome::Conflict);
        }
        let approved = match status {
            ReviewStatus::Pending => None,
            ReviewStatus::Rejected => Some(false),
            ReviewStatus::Approved => {
                let draft: Json<Draft> = sqlx::query_scalar(
                    "SELECT content FROM izvod.event_drafts
                     WHERE channel_id = $1 AND event_id = $2 AND version = $3",
                )
                .bind(channel)
                .bind(event)
                .bind(expected_version)
                .fetch_one(&mut *tx)
                .await?;
                if !inputs_current(&mut tx, channel, event, &current.format, &draft).await? {
                    return Ok(ReviewOutcome::Conflict);
                }
                Some(true)
            }
        };
        sqlx::query(
            "UPDATE izvod.event_drafts SET owner_approved = $4
             WHERE channel_id = $1 AND event_id = $2 AND version = $3",
        )
        .bind(channel)
        .bind(event)
        .bind(expected_version)
        .bind(approved)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(ReviewOutcome::Recorded)
    }

    async fn find_draft(&self, channel: i32, event: i64, version: Option<i64>) -> Result<Option<DraftVersion>> {
        let row = sqlx::query_as::<_, (i64, Json<Draft>, Option<bool>)>(
            "SELECT version, content, owner_approved FROM izvod.event_drafts WHERE channel_id = $1 AND event_id = $2
               AND ($3::bigint IS NULL OR version = $3) ORDER BY version DESC LIMIT 1",
        )
        .bind(channel)
        .bind(event)
        .bind(version)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(version, content, approved)| DraftVersion {
            review_status: match approved {
                None => ReviewStatus::Pending,
                Some(true) => ReviewStatus::Approved,
                Some(false) => ReviewStatus::Rejected,
            },
            version,
            draft: content.0,
        }))
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::channels::ChannelStore;
    use izvod_application::events::drafts::{DraftError, edit};
    use izvod_application::events::evidence::{CitedFinding, EvidenceReport, EvidenceStore, Finding, SourceRole};
    use izvod_domain::channels::ChannelSettings;
    use jiff::Timestamp;

    use super::*;

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn revisions_are_scoped_and_recheck_inputs_after_generation() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("News", "Space")?).await?.id;
        let event = super::super::create_event(&mut *db.pool.acquire().await?, channel).await?;
        let url = "https://example.org/launch";
        let material_id = sqlx::query_scalar(
            "INSERT INTO izvod.materials (channel_id, event_id, article_url, url_digest)
             VALUES ($1, $2, $3, sha256(convert_to($3, 'UTF8'))) RETURNING id",
        )
        .bind(channel)
        .bind(event)
        .bind(url)
        .fetch_one(&db.pool)
        .await?;
        let mut report = EvidenceReport {
            claim: "Launch".into(),
            reason: "Flight log".into(),
            score: None,
            sources: vec![CitedFinding {
                finding: Finding {
                    material_id,
                    role: SourceRole::Primary,
                    origin_id: Some(material_id),
                },
                article_url: url.into(),
            }],
            provider: "ollama".into(),
            model: "fixture".into(),
            checked_at: Timestamp::UNIX_EPOCH,
        };
        let evidence = db.save_evidence(channel, event, 1, &report).await?.unwrap();
        let format = db.draft_settings(channel, event).await?.unwrap().format;
        let mut version = DraftVersion {
            review_status: ReviewStatus::Pending,
            version: 1,
            draft: Draft {
                text: format!("Launch\n\n{url}"),
                language: format.language().into(),
                style: format.style().into(),
                max_characters: format.max_characters(),
                evidence,
                provider: "ollama".into(),
                model: "fixture".into(),
                generated_at: Timestamp::UNIX_EPOCH,
                edited_at: None,
            },
        };
        let (a, b) = tokio::try_join!(
            db.append_draft(channel, event, &version),
            db.append_draft(channel, event, &version)
        )?;
        assert_ne!(a, b);
        assert!(matches!(
            db.review_draft(channel, event, 1, ReviewStatus::Approved).await?,
            ReviewOutcome::Recorded
        ));
        version.version = 2;
        report.reason = "Updated flight log".into();
        let refreshed = db.save_evidence(channel, event, 1, &report).await?.unwrap();
        assert!(!db.append_draft(channel, event, &version).await?);
        assert!(matches!(
            db.review_draft(channel, event, 1, ReviewStatus::Approved).await?,
            ReviewOutcome::Conflict
        ));
        version.draft.evidence = refreshed;
        assert!(db.append_draft(channel, event, &version).await?);
        assert!(db.find_draft(-1, event, None).await?.is_none());
        assert_eq!(db.find_draft(channel, event, None).await?.unwrap().version, 2);
        let first = db.find_draft(channel, event, Some(1)).await?.unwrap();
        assert_eq!(first.draft.evidence.report.reason, "Flight log");

        assert_eq!(first.review_status, ReviewStatus::Approved);
        assert_eq!(
            db.find_draft(channel, event, None).await?.unwrap().review_status,
            ReviewStatus::Pending
        );
        assert!(matches!(
            db.review_draft(-1, event, 2, ReviewStatus::Approved).await?,
            ReviewOutcome::Missing
        ));
        assert!(matches!(
            db.review_draft(channel, event, 1, ReviewStatus::Rejected).await?,
            ReviewOutcome::Conflict
        ));
        assert!(matches!(
            db.review_draft(channel, event, 2, ReviewStatus::Rejected).await?,
            ReviewOutcome::Recorded
        ));
        let unchanged = edit(&db, channel, event, 2, &version.draft.text).await.unwrap();
        assert_eq!(unchanged.version, 2);
        assert_eq!(unchanged.review_status, ReviewStatus::Rejected);
        let text = format!("Edited launch report\n\n{url}");
        let edited = edit(&db, channel, event, 2, &text).await.unwrap();
        assert_eq!(edited.version, 3);
        assert_eq!(edited.review_status, ReviewStatus::Pending);
        assert_eq!(edited.draft.text, text);
        assert!(edited.draft.edited_at.is_some());
        assert_eq!(edited.draft.generated_at, Timestamp::UNIX_EPOCH);
        assert!(matches!(
            edit(&db, channel, event, 2, &text).await,
            Err(DraftError::Conflict)
        ));
        assert_eq!(
            db.find_draft(channel, event, Some(2)).await?.unwrap().review_status,
            ReviewStatus::Rejected
        );

        db.update_publication_settings(channel, PostFormat::new("French", "Brief", 1500)?, None)
            .await?;
        version.version = 4;
        assert!(!db.append_draft(channel, event, &version).await?);
        assert!(matches!(
            db.review_draft(channel, event, 3, ReviewStatus::Approved).await?,
            ReviewOutcome::Conflict
        ));
        assert!(db.find_draft(channel, event, Some(4)).await?.is_none());
        Ok(())
    }
}
