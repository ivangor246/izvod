use anyhow::{Context, Result};
use izvod_application::assessment::{AssessmentInput, AssessmentStore, SavedAssessment};
use jiff::Timestamp;
use sqlx::Row;
use sqlx::types::Json;

use super::Postgres;

impl AssessmentStore for Postgres {
    async fn assessment_input(&self, channel_id: i32, material_id: i64) -> Result<Option<AssessmentInput>> {
        let row = sqlx::query(
            "SELECT c.topic, m.title, m.body, (extract(epoch FROM m.published_at) * 1000000)::bigint AS published_us
             FROM izvod.materials m JOIN izvod.channels c ON c.id = m.channel_id
             WHERE m.channel_id = $1 AND m.id = $2",
        )
        .bind(channel_id)
        .bind(material_id)
        .fetch_optional(&self.pool)
        .await
        .context("Could not load the material for assessment")?;
        row.map(|row| {
            let published: Option<i64> = row.try_get("published_us")?;
            Ok(AssessmentInput {
                topic: row.try_get("topic")?,
                title: row.try_get("title")?,
                body: row.try_get("body")?,
                published_at: published.map(Timestamp::from_microsecond).transpose()?,
            })
        })
        .transpose()
    }

    async fn save_assessment(&self, channel_id: i32, material_id: i64, assessment: &SavedAssessment) -> Result<bool> {
        let updated = sqlx::query(
            "UPDATE izvod.materials SET assessment = $3, classification_available_at = NULL,
                classification_review_required = false, matching_event_ids = '{}' WHERE channel_id = $1 AND id = $2",
        )
        .bind(channel_id)
        .bind(material_id)
        .bind(Json(assessment))
        .execute(&self.pool)
        .await
        .context("Could not save the material assessment")?;
        Ok(updated.rows_affected() == 1)
    }

    async fn saved_assessment(&self, channel_id: i32, material_id: i64) -> Result<Option<SavedAssessment>> {
        let saved = sqlx::query_scalar::<_, Json<SavedAssessment>>(
            "SELECT assessment FROM izvod.materials WHERE channel_id = $1 AND id = $2 AND assessment IS NOT NULL",
        )
        .bind(channel_id)
        .bind(material_id)
        .fetch_optional(&self.pool)
        .await
        .context("Could not load the material assessment")?;
        Ok(saved.map(|record| record.0))
    }
}

#[cfg(test)]
mod tests {
    use izvod_application::assessment::{
        AssessmentError, MaterialAssessment, MaterialAssessor, Rating, assess_and_save,
    };
    use izvod_application::channels::ChannelStore;
    use izvod_application::model_settings::{ModelError, ModelSelection, ModelSettingsStore};
    use izvod_domain::channels::ChannelSettings;

    use super::*;

    struct FixtureModel;

    impl MaterialAssessor for FixtureModel {
        async fn assess(
            &self,
            selection: &ModelSelection,
            article: AssessmentInput,
            _assessed_at: Timestamp,
        ) -> Result<MaterialAssessment, ModelError> {
            if selection.model() == "unavailable" {
                return Err(ModelError::Provider);
            }
            Ok(MaterialAssessment {
                relevance: Rating::High,
                timeliness: Rating::Unknown,
                interest: Rating::Medium,
                reason: article.topic,
            })
        }
    }

    #[tokio::test]
    #[ignore = "uses the isolated PostgreSQL database from make test-integration"]
    async fn refreshes_only_the_requested_material_after_success() -> Result<()> {
        let db = Postgres::connect().await?;
        let channel = db.insert_channel(ChannelSettings::new("Science", "Space")?).await?.id;
        let other = db.insert_channel(ChannelSettings::new("Other", "Art")?).await?.id;
        let id = sqlx::query_scalar(
            "INSERT INTO izvod.materials (channel_id, article_url, url_digest, title)
             VALUES ($1, $2, sha256(convert_to($2, 'UTF8')), 'Space news') RETURNING id",
        )
        .bind(channel)
        .bind("https://example.org/space")
        .fetch_one(&db.pool)
        .await?;
        assert!(db.saved_assessment(channel, id).await?.is_none());
        db.set_model_selection(&ModelSelection::parse("ollama", "fixture")?)
            .await?;
        let result = assess_and_save(&db, &FixtureModel, channel, id).await.unwrap();
        let first = db.saved_assessment(channel, id).await?.unwrap();
        assert_eq!(serde_json::to_value(result)?, serde_json::to_value(&first.result)?);
        assert_eq!(
            (&*first.topic, &*first.provider, &*first.model),
            ("Space", "ollama", "fixture")
        );
        assert!(db.saved_assessment(other, id).await?.is_none());
        assert!(!db.save_assessment(other, id, &first).await?);

        db.update_channel(channel, ChannelSettings::new("Science", "Astronomy")?)
            .await?;
        db.set_model_selection(&ModelSelection::parse("ollama", "unavailable")?)
            .await?;
        assert!(matches!(
            assess_and_save(&db, &FixtureModel, channel, id).await,
            Err(AssessmentError::Model(ModelError::Provider))
        ));
        let retained = db.saved_assessment(channel, id).await?.unwrap();
        assert_eq!(serde_json::to_value(retained)?, serde_json::to_value(first)?);

        db.set_model_selection(&ModelSelection::parse("ollama", "replacement")?)
            .await?;
        assess_and_save(&db, &FixtureModel, channel, id).await.unwrap();
        db.clear_model_selection().await?;
        let latest = db.saved_assessment(channel, id).await?.unwrap();
        assert_eq!(latest.model, "replacement");
        assert_eq!(latest.topic, "Astronomy");
        assert_eq!(latest.result.reason, latest.topic);
        Ok(())
    }
}
