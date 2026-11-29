use std::future::Future;

use anyhow::Result;
use izvod_domain::publication_settings::PostFormat;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::evidence::{CitedFinding, EventEvidence, EvidenceStore, SourceRole};
use crate::model_settings::{ModelError, ModelSelection, ModelSettingsStore};

#[derive(Debug, Deserialize, Serialize)]
pub struct Draft {
    pub text: String,
    pub language: String,
    pub style: String,
    pub max_characters: i32,
    pub evidence: EventEvidence,
    pub provider: String,
    pub model: String,
    pub generated_at: Timestamp,
}

#[derive(Debug, Serialize)]
pub struct DraftVersion {
    pub version: i64,
    #[serde(flatten)]
    pub draft: Draft,
}

pub struct DraftSettings {
    pub current_version: i64,
    pub format: PostFormat,
}

pub trait DraftStore {
    fn draft_settings(&self, channel: i32, event: i64) -> impl Future<Output = Result<Option<DraftSettings>>> + Send;
    fn append_draft(
        &self,
        channel: i32,
        event: i64,
        version: &DraftVersion,
    ) -> impl Future<Output = Result<bool>> + Send;
    fn find_draft(
        &self,
        channel: i32,
        event: i64,
        version: Option<i64>,
    ) -> impl Future<Output = Result<Option<DraftVersion>>> + Send;
}

pub trait DraftWriter {
    fn write(
        &self,
        model: &ModelSelection,
        evidence: &EventEvidence,
        format: &PostFormat,
        body_limit: usize,
    ) -> impl Future<Output = Result<String, ModelError>> + Send;
}

#[derive(Debug)]
pub enum DraftError {
    MissingEvent,
    MissingEvidence,
    MissingModel,
    Conflict,
    NoSupportingSource,
    InsufficientSpace,
    Model(ModelError),
    Storage(anyhow::Error),
}

fn citation_footer(sources: &[CitedFinding]) -> Result<String, DraftError> {
    if !sources.iter().any(|s| s.finding.role.supports()) {
        return Err(DraftError::NoSupportingSource);
    }
    let links: Vec<_> = sources
        .iter()
        .filter(|s| s.finding.role != SourceRole::Inconclusive)
        .map(|s| s.article_url.as_str())
        .collect();
    Ok(format!("\n\n{}", links.join("\n")))
}

fn render(body: &str, footer: &str, body_limit: usize) -> Result<String, ModelError> {
    let body = body.trim();
    if body.is_empty() || body.chars().count() > body_limit || body.chars().any(|c| c.is_control() && c != '\n') {
        return Err(ModelError::Provider);
    }
    let lower = body.to_ascii_lowercase();
    if lower.contains("://") || lower.contains("www.") {
        return Err(ModelError::Provider);
    }
    Ok(format!("{body}{footer}"))
}

pub async fn generate(
    store: &(impl DraftStore + EvidenceStore + ModelSettingsStore),
    writer: &impl DraftWriter,
    channel: i32,
    event: i64,
    expected_version: i64,
) -> Result<DraftVersion, DraftError> {
    let settings = store
        .draft_settings(channel, event)
        .await
        .map_err(DraftError::Storage)?
        .ok_or(DraftError::MissingEvent)?;
    if settings.current_version != expected_version {
        return Err(DraftError::Conflict);
    }
    let evidence = store
        .saved_evidence(channel, event)
        .await
        .map_err(DraftError::Storage)?
        .ok_or(DraftError::MissingEvidence)?;
    let format = settings.format;
    let footer = citation_footer(&evidence.report.sources)?;
    let body_limit = (format.max_characters() as usize)
        .checked_sub(footer.chars().count())
        .filter(|remaining| *remaining > 0)
        .ok_or(DraftError::InsufficientSpace)?;
    let model = store
        .model_selection()
        .await
        .map_err(DraftError::Storage)?
        .ok_or(DraftError::MissingModel)?;
    let body = writer
        .write(&model, &evidence, &format, body_limit)
        .await
        .map_err(DraftError::Model)?;
    let version = DraftVersion {
        version: expected_version.checked_add(1).ok_or(DraftError::Conflict)?,
        draft: Draft {
            text: render(&body, &footer, body_limit).map_err(DraftError::Model)?,
            language: format.language().into(),
            style: format.style().into(),
            max_characters: format.max_characters(),
            evidence,
            provider: model.provider.as_str().into(),
            model: model.model().into(),
            generated_at: Timestamp::now(),
        },
    };
    if !store
        .append_draft(channel, event, &version)
        .await
        .map_err(DraftError::Storage)?
    {
        return Err(DraftError::Conflict);
    }
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cites_support_and_contradictions_and_requires_at_least_one_supporting_source() {
        use crate::events::evidence::Finding;
        let sources = [
            (SourceRole::Contradicting, "https://example.org/dispute"),
            (SourceRole::Inconclusive, "https://example.org/unrelated"),
            (SourceRole::Primary, "https://example.org/log"),
        ]
        .map(|(role, url)| CitedFinding {
            finding: Finding {
                material_id: 1,
                role,
                origin_id: None,
            },
            article_url: url.into(),
        });
        assert!(matches!(
            citation_footer(&sources[..2]),
            Err(DraftError::NoSupportingSource)
        ));
        assert_eq!(
            citation_footer(&sources).unwrap(),
            "\n\nhttps://example.org/dispute\nhttps://example.org/log"
        );
    }

    #[test]
    fn enforces_the_body_budget_in_unicode_characters_without_truncation() {
        assert_eq!(
            render("  Пуск 🚀  ", "\n\nhttps://example.org", 6).unwrap(),
            "Пуск 🚀\n\nhttps://example.org"
        );
        assert!(render("Пуск 🚀!", "", 6).is_err());
        for body in [" ", "x\0y", "a\rb", "HTTPS://elsewhere.example", "www.example.org"] {
            assert!(render(body, "", 100).is_err());
        }
    }
}
