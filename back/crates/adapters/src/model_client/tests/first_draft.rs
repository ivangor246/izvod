use std::num::NonZeroU8;

use anyhow::Result;
use izvod_application::channels::ChannelStore;
use izvod_application::events::assignment::{Assignment, classify};
use izvod_application::events::drafts::{DraftStore, ReviewOutcome, ReviewStatus, generate};
use izvod_application::events::evidence::check_event;
use izvod_application::events::listing::{EventQueue, EventReader};
use izvod_application::materials::collection::{ArticleReader, SavedArticle, collect_article};
use izvod_application::model_settings::{ModelSelection, ModelSettingsStore};
use izvod_domain::channels::ChannelSettings;
use izvod_domain::web_url::WebUrl;
use serde_json::{Value, json};

use super::ollama_fixture;
use crate::postgres::Postgres;

struct ObservatoryReport;

impl ArticleReader for ObservatoryReport {
    async fn read_article(&self, _: &WebUrl) -> Result<String> {
        Ok("<article>Our telescope recorded first light.</article>".into())
    }
}

#[tokio::test]
#[ignore = "uses the isolated PostgreSQL database with the server stopped by make test-integration"]
async fn reviews_first_draft_from_an_article_link() -> Result<()> {
    let db = Postgres::connect().await?;
    db.set_model_selection(&ModelSelection::parse("ollama", "fixture:local")?)
        .await?;
    let channel = db
        .insert_channel(ChannelSettings::new("Observatory", "Astronomy")?)
        .await?
        .id;
    let url = WebUrl::parse("https://example.org/telescope#observation").unwrap();
    let SavedArticle::Created(material) = collect_article(&db, &ObservatoryReport, channel, &url, None)
        .await
        .unwrap()
    else {
        anyhow::bail!("Expected a new article");
    };
    let reply = json!({
        "claim": "First light", "reason": "The observatory reports its own observation.", "score": null,
        "findings": [{"material_id": material, "origin_id": material, "role": "primary"}]
    });
    let (model, request) = ollama_fixture(reply.to_string()).await?;
    let Assignment::Assigned(event) = classify(&db, &model, channel, material).await.unwrap() else {
        anyhow::bail!("Expected the first article to start an event");
    };
    let evidence = check_event(&db, &model, channel, event).await.unwrap();
    assert!(evidence.policy_accepted);
    let request = request.await?;
    let input: Value = serde_json::from_str(request["messages"][1]["content"].as_str().unwrap())?;
    assert_eq!(input["articles"][0]["excerpt"], "Our telescope recorded first light.");
    assert_eq!(input["articles"][0]["article_url"], url.as_str());

    let (model, request) = ollama_fixture("The telescope recorded first light.").await?;
    let draft = generate(&db, &model, channel, event, 0).await.unwrap();
    request.await?;
    assert_eq!(draft.version, 1);
    assert_eq!(draft.review_status, ReviewStatus::Pending);
    assert_eq!(
        draft.draft.text,
        format!("The telescope recorded first light.\n\n{}", url.as_str())
    );

    let queue = || db.list_events(channel, Some(EventQueue::Review), None, NonZeroU8::MIN);
    let pending = queue().await?.unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, event);
    assert_eq!(pending[0].draft.as_ref().unwrap().version, draft.version);
    let outcome = db
        .review_draft(channel, event, draft.version, ReviewStatus::Approved)
        .await?;
    assert!(matches!(outcome, ReviewOutcome::Recorded));
    assert!(queue().await?.unwrap().is_empty());
    let approved = db.find_draft(channel, event, Some(draft.version)).await?.unwrap();
    assert_eq!(approved.review_status, ReviewStatus::Approved);
    db.clear_model_selection().await?;
    Ok(())
}
