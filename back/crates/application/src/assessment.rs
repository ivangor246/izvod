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

pub trait MaterialAssessor {
    fn assess(
        &self,
        selection: &ModelSelection,
        article: AssessmentInput,
    ) -> impl Future<Output = Result<MaterialAssessment, ModelError>> + Send;
}

pub struct AssessmentInput {
    pub topic: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub published_at: Option<Timestamp>,
}

pub trait AssessmentSource {
    fn assessment_input(
        &self,
        channel_id: i32,
        material_id: i64,
    ) -> impl Future<Output = Result<Option<AssessmentInput>>> + Send;
}

pub enum AssessmentError {
    MissingMaterial,
    MissingModel,
    Storage(anyhow::Error),
    Model(ModelError),
}

pub async fn preview(
    store: &(impl AssessmentSource + ModelSettingsStore),
    assessor: &impl MaterialAssessor,
    channel_id: i32,
    material_id: i64,
) -> Result<MaterialAssessment, AssessmentError> {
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
    assessor
        .assess(&selection, article)
        .await
        .map_err(AssessmentError::Model)
}
