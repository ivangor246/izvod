use anyhow::Result;
use izvod_application::channels::ChannelStore;
use izvod_application::events::drafts::{Draft, DraftStore, DraftVersion, ReviewStatus};
use izvod_application::events::evidence::{CitedFinding, EvidenceReport, EvidenceStore, Finding, SourceRole};
use izvod_domain::channels::ChannelSettings;
use jiff::Timestamp;

use super::{Postgres, create_event};

pub(super) const LAUNCH_URL: &str = "https://example.org/launch";

pub(super) async fn draft_fixture(db: &Postgres) -> Result<(i32, i64, DraftVersion)> {
    let channel = db.insert_channel(ChannelSettings::new("News", "Space")?).await?.id;
    let event = create_event(&mut *db.pool.acquire().await?, channel).await?;
    let url = LAUNCH_URL;
    let material_id = sqlx::query_scalar(
        "INSERT INTO izvod.materials (channel_id, event_id, article_url, url_digest)
         VALUES ($1, $2, $3, sha256(convert_to($3, 'UTF8'))) RETURNING id",
    )
    .bind(channel)
    .bind(event)
    .bind(url)
    .fetch_one(&db.pool)
    .await?;
    let report = EvidenceReport {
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
    let version = DraftVersion {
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
    Ok((channel, event, version))
}
