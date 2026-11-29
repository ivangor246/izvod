use std::num::NonZeroU8;

use izvod_application::channels::ChannelStore;
use izvod_application::events::assignment::{AssignmentStore, Decision};
use izvod_application::events::drafts::{DraftStore, ReviewStatus};
use izvod_application::events::evidence::{
    Article, EventEvidence, EvidenceAnalysis, EvidenceStore, Finding, SourceRole, check_event,
};
use izvod_application::events::{EventStore, ReviewedGroups, SaveEvents};
use izvod_application::materials::MaterialReader;
use izvod_application::model_settings::{ModelError, ModelSelection, ModelSettingsStore};
use izvod_application::search::SearchResult;
use izvod_application::search::collection::ArticleStore;
use izvod_domain::channels::ChannelSettings;
use izvod_domain::publication_settings::PostFormat;
use izvod_domain::web_url::WebUrl;

use super::*;

struct Fixture;

impl EvidenceChecker for Fixture {
    async fn check(&self, _: &ModelSelection, articles: Vec<Article>) -> Result<EvidenceAnalysis, ModelError> {
        Ok(EvidenceAnalysis {
            claim: "Launch recorded".into(),
            reason: "Compared the reports".into(),
            score: None,
            findings: articles
                .into_iter()
                .map(|article| {
                    let supported = article.title.as_deref() == Some("log");
                    Finding {
                        material_id: article.id,
                        role: if supported {
                            SourceRole::Primary
                        } else {
                            SourceRole::Inconclusive
                        },
                        origin_id: supported.then_some(article.id),
                    }
                })
                .collect(),
        })
    }
}

impl DraftWriter for Fixture {
    async fn write(
        &self,
        _: &ModelSelection,
        _: &EventEvidence,
        _: &PostFormat,
        _: usize,
    ) -> Result<String, ModelError> {
        Ok("Launch recorded".into())
    }
}

async fn material(db: &Postgres, channel: i32, title: &str) -> Result<i64> {
    let article = SearchResult {
        article_url: WebUrl::parse(&format!("https://example.org/{title}")).unwrap(),
        title: title.into(),
        description: None,
    };
    db.insert_article(channel, &article, title.into()).await?;
    Ok(db
        .list_materials(channel, None, NonZeroU8::new(1).unwrap())
        .await?
        .unwrap()[0]
        .id)
}

#[tokio::test]
#[ignore = "uses the isolated PostgreSQL database with the server stopped by make test-integration"]
async fn prepares_first_event_drafts_in_the_background() -> Result<()> {
    let db = Postgres::connect().await?;
    let channel = db.insert_channel(ChannelSettings::new("News", "Space")?).await?.id;
    let id = material(&db, channel, "announcement").await?;
    let group = ReviewedGroups::new(vec![vec![id]]).unwrap();
    let SaveEvents::Saved { events, .. } = db.save_events(channel, &group).await? else {
        anyhow::bail!("Expected a new event");
    };
    let event = events[0].id;
    db.set_model_selection(&ModelSelection::parse("ollama", "fixture")?)
        .await?;
    assert!(db.claim_preparation(false).await?.is_none());
    db.set_auto_prepare(channel, true).await?;

    let (left, right) = tokio::try_join!(db.claim_preparation(false), db.claim_preparation(false))?;
    assert_ne!(left.is_some(), right.is_some());
    let lease = left.or(right).unwrap();
    let late = prepare(&db, &Fixture, &lease).await?;
    db.set_auto_prepare(channel, false).await?;
    db.set_auto_prepare(channel, true).await?;
    assert!(!db.finish_preparation(lease, Some(&late)).await?);
    assert!(db.saved_evidence(channel, event).await?.is_none());
    assert!(prepare_next(&db, &Fixture, false).await?);
    assert!(db.claim_preparation(false).await?.is_none());

    let log = material(&db, channel, "log").await?;
    db.assign(channel, log, Decision::Reviewed(event)).await?;
    let lease = db.claim_preparation(false).await?.unwrap();
    assert!(lease.needs_evidence);
    let late = prepare(&db, &Fixture, &lease).await?;
    let manual = check_event(&db, &Fixture, channel, event).await.unwrap();
    assert!(!db.finish_preparation(lease, Some(&late)).await?);
    assert_eq!(db.saved_evidence(channel, event).await?.unwrap(), manual);

    let lease = db.claim_preparation(false).await?.unwrap();
    assert!(!lease.needs_evidence);
    let stale = prepare(&db, &Fixture, &lease).await?;
    let extra = material(&db, channel, "followup").await?;
    db.assign(channel, extra, Decision::Reviewed(event)).await?;
    assert!(!db.finish_preparation(lease, Some(&stale)).await?);
    assert!(prepare_next(&db, &Fixture, false).await?);
    assert!(prepare_next(&db, &Fixture, false).await?);

    let draft = db.find_draft(channel, event, None).await?.unwrap();
    assert_eq!(draft.version, 1);
    assert_eq!(draft.review_status, ReviewStatus::Pending);
    assert_eq!(draft.draft.evidence.total_materials, 3);
    assert_eq!(draft.draft.text, "Launch recorded\n\nhttps://example.org/log");
    db.review_draft(channel, event, 1, ReviewStatus::Rejected).await?;
    assert!(db.claim_preparation(false).await?.is_none());
    db.clear_model_selection().await?;
    Ok(())
}
