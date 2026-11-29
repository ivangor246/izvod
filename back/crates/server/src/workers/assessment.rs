use std::time::Duration;

use anyhow::Result;
use izvod_adapters::postgres::Postgres;
use izvod_application::assessment::{MaterialAssessor, evaluate};
use tokio::time::timeout;

pub(super) async fn assess_next(
    database: &Postgres,
    models: &impl MaterialAssessor,
    has_credential_store: bool,
) -> Result<bool> {
    let Some(lease) = database.claim_assessment(has_credential_store).await? else {
        return Ok(false);
    };
    let material_id = lease.material_id;
    let attempt = evaluate(database, models, lease.channel_id, material_id);
    let result = match timeout(Duration::from_secs(90), attempt).await {
        Ok(Ok(saved)) => Some(saved),
        Ok(Err(error)) => {
            tracing::warn!(material_id, ?error, "Background assessment failed");
            None
        }
        Err(_) => {
            tracing::warn!(material_id, "Background assessment timed out");
            None
        }
    };
    database.finish_assessment(lease, result.as_ref()).await?;
    Ok(result.is_some())
}

#[cfg(test)]
mod tests {
    use izvod_application::assessment::{
        AssessmentInput, AssessmentStore, MaterialAssessment, Rating, assess_and_save,
    };
    use izvod_application::channels::ChannelStore;
    use izvod_application::model_settings::{ModelError, ModelSelection, ModelSettingsStore};
    use izvod_application::search::SearchResult;
    use izvod_application::search::collection::ArticleStore;
    use izvod_domain::channels::ChannelSettings;
    use izvod_domain::web_url::WebUrl;
    use jiff::Timestamp;

    use super::*;

    struct FixtureModel;

    impl MaterialAssessor for FixtureModel {
        async fn assess(
            &self,
            _: &ModelSelection,
            input: AssessmentInput,
            _: Timestamp,
        ) -> Result<MaterialAssessment, ModelError> {
            if input.title.as_deref() == Some("unavailable") {
                return Err(ModelError::Provider);
            }
            Ok(MaterialAssessment {
                relevance: Rating::High,
                interest: Rating::Medium,
                timeliness: Rating::Unknown,
                reason: input.topic,
            })
        }
    }

    async fn insert(db: &Postgres, channel: i32, name: &str) -> Result<()> {
        let result = SearchResult {
            article_url: WebUrl::parse(&format!("https://example.org/{name}")).unwrap(),
            title: name.into(),
            description: None,
        };
        db.insert_article(channel, &result, "Article".into()).await?;
        Ok(())
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database with the server stopped by make test-integration"]
    async fn assesses_pending_materials() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("News", "Astronomy")?).await?.id;
        insert(&db, channel, "article").await?;
        let local = ModelSelection::parse("ollama", "fixture")?;
        db.set_model_selection(&local).await?;
        assert!(db.claim_assessment(false).await?.is_none());
        db.set_auto_assess(channel, true).await?;
        db.set_model_selection(&ModelSelection::parse("openai", "fixture")?)
            .await?;
        assert!(db.claim_assessment(false).await?.is_none());
        db.set_model_selection(&local).await?;
        let (first, second) = tokio::try_join!(
            assess_next(&db, &FixtureModel, false),
            assess_next(&db, &FixtureModel, false)
        )?;
        assert_ne!(first, second);
        assert!(db.claim_assessment(false).await?.is_none());

        insert(&db, channel, "unavailable").await?;
        assert!(!assess_next(&db, &FixtureModel, false).await?);
        assert!(db.claim_assessment(false).await?.is_none());

        insert(&db, channel, "manual").await?;
        let lease = db.claim_assessment(false).await?.unwrap();
        let id = lease.material_id;
        let mut background = evaluate(&db, &FixtureModel, channel, id).await.unwrap();
        background.result.reason = "Late background result".into();
        assess_and_save(&db, &FixtureModel, channel, id).await.unwrap();
        db.finish_assessment(lease, Some(&background)).await?;
        assert_eq!(
            db.saved_assessment(channel, id).await?.unwrap().result.reason,
            "Astronomy"
        );
        db.clear_model_selection().await?;
        Ok(())
    }
}
