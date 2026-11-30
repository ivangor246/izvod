use anyhow::Result;
use izvod_adapters::postgres::Postgres;
use izvod_application::events::{EventGrouper, assignment::compare};
use tokio::time::timeout;

use super::ModelJob;

pub(super) async fn classify_next(database: &Postgres, models: &impl EventGrouper, job: ModelJob) -> Result<bool> {
    let Some(lease) = database.claim_classification(job.has_credentials, job.lease()).await? else {
        return Ok(false);
    };
    let material_id = lease.material_id;
    let attempt = compare(database, models, lease.channel_id, material_id);
    let comparison = match timeout(job.deadline, attempt).await {
        Ok(Ok(comparison)) => Some(comparison),
        Ok(Err(error)) => {
            tracing::warn!(material_id, ?error, "Background classification failed");
            None
        }
        Err(_) => {
            tracing::warn!(material_id, "Background classification timed out");
            None
        }
    };
    let compared = comparison.is_some();
    database.finish_classification(lease, comparison).await?;
    Ok(compared)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU8;

    use izvod_application::assessment::{AssessmentStore, MaterialAssessment, Rating, SavedAssessment};
    use izvod_application::channels::ChannelStore;
    use izvod_application::events::assignment::{Assignment, AssignmentStore, Decision, classify};
    use izvod_application::events::{EventGrouping, EventMaterial};
    use izvod_application::materials::collection::{ArticleStore, SavedArticle};
    use izvod_application::materials::{MaterialQueue, MaterialReader};
    use izvod_application::model_settings::{ModelError, ModelSelection, ModelSettingsStore};
    use izvod_domain::channels::ChannelSettings;
    use izvod_domain::web_url::WebUrl;
    use jiff::Timestamp;

    use super::*;
    use crate::workers::TEST_JOB;

    enum Model {
        Together,
        Separate,
        Unavailable,
    }

    impl EventGrouper for Model {
        async fn group(&self, _: &ModelSelection, materials: Vec<EventMaterial>) -> Result<EventGrouping, ModelError> {
            let ids = materials.into_iter().map(|material| material.id);
            let groups = match self {
                Self::Together => vec![ids.collect()],
                Self::Separate => ids.map(|id| vec![id]).collect(),
                Self::Unavailable => return Err(ModelError::Provider),
            };
            Ok(EventGrouping { groups })
        }
    }

    fn assessment() -> SavedAssessment {
        SavedAssessment {
            topic: "Space".into(),
            provider: "ollama".into(),
            model: "fixture".into(),
            assessed_at: Timestamp::now(),
            result: MaterialAssessment {
                relevance: Rating::High,
                timeliness: Rating::Medium,
                interest: Rating::Medium,
                reason: "Matches the topic".into(),
            },
        }
    }

    async fn insert(db: &Postgres, channel: i32, name: &str, score: &SavedAssessment) -> Result<i64> {
        let url = WebUrl::parse(&format!("https://example.org/{name}")).unwrap();
        let SavedArticle::Created(id) = db.insert_article(channel, &url, Some(name), name.into()).await? else {
            anyhow::bail!("Expected a new material");
        };
        assert!(db.save_assessment(channel, id, score).await?);
        Ok(id)
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database with the server stopped by make test-integration"]
    async fn classifies_eligible_materials() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("News", "Space")?).await?.id;
        let good = assessment();
        for n in 0..4 {
            let mut excluded = assessment();
            match n {
                0 => excluded.topic = "Old topic".into(),
                1 => excluded.result.relevance = Rating::Low,
                2 => excluded.result.interest = Rating::Unknown,
                _ => excluded.result.timeliness = Rating::Low,
            }
            insert(&db, channel, &format!("excluded-{n}"), &excluded).await?;
        }
        let first = insert(&db, channel, "first", &good).await?;
        assert!(db.claim_classification(false, TEST_JOB.lease()).await?.is_none());
        db.set_auto_classify(channel, true).await?;
        db.clear_model_selection().await?;
        let (left, right) = tokio::try_join!(
            classify_next(&db, &Model::Unavailable, TEST_JOB),
            classify_next(&db, &Model::Unavailable, TEST_JOB)
        )?;
        assert_ne!(left, right);
        let event = db
            .find_material(channel, first)
            .await?
            .unwrap()
            .summary
            .event_id
            .unwrap();
        let incoming = insert(&db, channel, "incoming", &good).await?;
        assert!(db.claim_classification(false, TEST_JOB.lease()).await?.is_none());
        db.set_model_selection(&ModelSelection::parse("ollama", "fixture")?)
            .await?;
        let lease = db.claim_classification(false, TEST_JOB.lease()).await?.unwrap();
        assert_eq!(lease.material_id, incoming);
        let comparison = compare(&db, &Model::Separate, channel, incoming).await.unwrap();
        db.save_assessment(channel, incoming, &good).await?;
        db.finish_classification(lease, Some(comparison)).await?;
        assert!(
            db.find_material(channel, incoming)
                .await?
                .unwrap()
                .summary
                .event_id
                .is_none()
        );
        assert!(classify_next(&db, &Model::Together, TEST_JOB).await?);
        assert_eq!(
            db.find_material(channel, incoming).await?.unwrap().summary.event_id,
            Some(event)
        );

        let separate = insert(&db, channel, "other-event", &good).await?;
        assert!(classify_next(&db, &Model::Separate, TEST_JOB).await?);
        let ambiguous = insert(&db, channel, "ambiguous", &good).await?;
        assert!(!classify_next(&db, &Model::Unavailable, TEST_JOB).await?);
        assert!(db.claim_classification(false, TEST_JOB.lease()).await?.is_none());
        db.save_assessment(channel, ambiguous, &good).await?;
        assert!(classify_next(&db, &Model::Together, TEST_JOB).await?);
        let material = db.find_material(channel, ambiguous).await?.unwrap().summary;
        assert!(material.classification_review_required);
        assert_eq!(material.event_id, None);
        assert!(db.claim_classification(false, TEST_JOB.lease()).await?.is_none());
        let queue = Some(MaterialQueue::ClassificationReview);
        let manual = insert(&db, channel, "manual-review", &good).await?;
        let other_event = db
            .find_material(channel, separate)
            .await?
            .unwrap()
            .summary
            .event_id
            .unwrap();
        assert_eq!(material.matching_event_ids, [other_event, event]);
        assert_eq!(
            classify(&db, &Model::Together, channel, manual).await.unwrap(),
            Assignment::Ambiguous(vec![other_event, event])
        );
        let page = |before| db.list_materials(channel, queue, before, NonZeroU8::MIN);
        let first_page = page(None).await?.unwrap();
        assert_eq!(first_page[0].id, manual);
        assert_eq!(first_page[0].matching_event_ids, [other_event, event]);
        assert_eq!(page(Some(manual)).await?.unwrap()[0].id, ambiguous);
        assert!(page(Some(ambiguous)).await?.unwrap().is_empty());
        let other = db.insert_channel(ChannelSettings::new("Other", "Weather")?).await?.id;
        assert!(
            db.list_materials(other, queue, None, NonZeroU8::MIN)
                .await?
                .unwrap()
                .is_empty()
        );
        assert!(db.list_materials(-1, queue, None, NonZeroU8::MIN).await?.is_none());
        db.save_assessment(channel, manual, &good).await?;
        let reassessed = db.find_material(channel, manual).await?.unwrap().summary;
        assert!(reassessed.matching_event_ids.is_empty());
        assert_eq!(page(None).await?.unwrap()[0].id, ambiguous);
        db.assign(channel, ambiguous, Decision::Reviewed(event)).await?;
        let resolved = db.find_material(channel, ambiguous).await?.unwrap().summary;
        assert!(!resolved.classification_review_required);
        assert!(resolved.matching_event_ids.is_empty());
        assert_eq!(resolved.event_id, Some(event));
        assert!(page(None).await?.unwrap().is_empty());
        db.clear_model_selection().await?;
        Ok(())
    }
}
