use std::future::Future;

use anyhow::Result;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::model_settings::{ModelError, ModelSelection, ModelSettingsStore};

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    Low,
    Medium,
    High,
    Unknown,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialAssessment {
    pub relevance: Rating,
    pub timeliness: Rating,
    pub interest: Rating,
    pub reason: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SavedAssessment {
    pub topic: String,
    pub provider: String,
    pub model: String,
    pub assessed_at: Timestamp,
    pub result: MaterialAssessment,
}

pub trait MaterialAssessor {
    fn assess(
        &self,
        selection: &ModelSelection,
        article: AssessmentInput,
        assessed_at: Timestamp,
    ) -> impl Future<Output = Result<MaterialAssessment, ModelError>> + Send;
}

pub struct AssessmentInput {
    pub topic: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub published_at: Option<Timestamp>,
}

pub trait AssessmentStore {
    fn assessment_input(
        &self,
        channel_id: i32,
        material_id: i64,
    ) -> impl Future<Output = Result<Option<AssessmentInput>>> + Send;

    fn save_assessment(
        &self,
        channel_id: i32,
        material_id: i64,
        assessment: &SavedAssessment,
    ) -> impl Future<Output = Result<bool>> + Send;

    fn saved_assessment(
        &self,
        channel_id: i32,
        material_id: i64,
    ) -> impl Future<Output = Result<Option<SavedAssessment>>> + Send;
}

#[derive(Debug)]
pub enum AssessmentError {
    MissingMaterial,
    MissingModel,
    Storage(anyhow::Error),
    Model(ModelError),
}

pub async fn assess_and_save(
    store: &(impl AssessmentStore + ModelSettingsStore),
    assessor: &impl MaterialAssessor,
    channel_id: i32,
    material_id: i64,
) -> Result<MaterialAssessment, AssessmentError> {
    let saved = evaluate(store, assessor, channel_id, material_id).await?;
    if !store
        .save_assessment(channel_id, material_id, &saved)
        .await
        .map_err(AssessmentError::Storage)?
    {
        return Err(AssessmentError::MissingMaterial);
    }
    Ok(saved.result)
}

pub async fn evaluate(
    store: &(impl AssessmentStore + ModelSettingsStore),
    assessor: &impl MaterialAssessor,
    channel_id: i32,
    material_id: i64,
) -> Result<SavedAssessment, AssessmentError> {
    let article = store
        .assessment_input(channel_id, material_id)
        .await
        .map_err(AssessmentError::Storage)?
        .ok_or(AssessmentError::MissingMaterial)?;
    let selection = store
        .model_selection()
        .await
        .map_err(AssessmentError::Storage)?
        .ok_or(AssessmentError::MissingModel)?;
    let assessed_at = Timestamp::now();
    let topic = article.topic.clone();
    let result = assessor
        .assess(&selection, article, assessed_at)
        .await
        .map_err(AssessmentError::Model)?;
    Ok(SavedAssessment {
        topic,
        provider: selection.provider.as_str().to_owned(),
        model: selection.model().to_owned(),
        assessed_at,
        result,
    })
}
