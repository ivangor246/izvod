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
    pub edited_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    Pending,
    Approved,
    Rejected,
}

pub enum ReviewOutcome {
    Recorded,
    Missing,
    Conflict,
}

#[derive(Debug, Serialize)]
pub struct DraftVersion {
    pub version: i64,
    pub review_status: ReviewStatus,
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
    fn review_draft(
        &self,
        channel: i32,
        event: i64,
        expected_version: i64,
        status: ReviewStatus,
    ) -> impl Future<Output = Result<ReviewOutcome>> + Send;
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
    InvalidEdit,
    MissingDraft,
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

fn render(body: &str, footer: &str, body_limit: usize) -> Option<String> {
    let body = body.trim();
    if body.is_empty() || body.chars().count() > body_limit || body.chars().any(|c| c.is_control() && c != '\n') {
        return None;
    }
    let lower = body.to_ascii_lowercase();
    if lower.contains("://") || lower.contains("www.") {
        return None;
    }
    Some(format!("{body}{footer}"))
}

pub async fn generate(
    store: &(impl DraftStore + EvidenceStore + ModelSettingsStore),
    writer: &impl DraftWriter,
    channel: i32,
    event: i64,
    expected_version: i64,
) -> Result<DraftVersion, DraftError> {
    let version = compose(store, writer, channel, event, expected_version).await?;
    append(store, channel, event, version).await
}

pub async fn compose(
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
    Ok(DraftVersion {
        review_status: ReviewStatus::Pending,
        version: expected_version.checked_add(1).ok_or(DraftError::Conflict)?,
        draft: Draft {
            text: render(&body, &footer, body_limit).ok_or(DraftError::Model(ModelError::Provider))?,
            language: format.language().into(),
            style: format.style().into(),
            max_characters: format.max_characters(),
            evidence,
            provider: model.provider.as_str().into(),
            model: model.model().into(),
            generated_at: Timestamp::now(),
            edited_at: None,
        },
    })
}

async fn append(
    store: &impl DraftStore,
    channel: i32,
    event: i64,
    version: DraftVersion,
) -> Result<DraftVersion, DraftError> {
    if !store
        .append_draft(channel, event, &version)
        .await
        .map_err(DraftError::Storage)?
    {
        return Err(DraftError::Conflict);
    }
    Ok(version)
}

pub async fn edit(
    store: &impl DraftStore,
    channel: i32,
    event: i64,
    expected_version: i64,
    text: &str,
) -> Result<DraftVersion, DraftError> {
    let mut current = store
        .find_draft(channel, event, None)
        .await
        .map_err(DraftError::Storage)?
        .ok_or(DraftError::MissingDraft)?;
    if current.version != expected_version {
        return Err(DraftError::Conflict);
    }
    let edited = edited_text(
        text,
        &current.draft.evidence.report.sources,
        current.draft.max_characters,
    )?;
    if edited == current.draft.text {
        return Ok(current);
    }
    current.version = expected_version.checked_add(1).ok_or(DraftError::Conflict)?;
    current.draft.text = edited;
    current.draft.edited_at = Some(Timestamp::now());
    current.review_status = ReviewStatus::Pending;
    append(store, channel, event, current).await
}

fn edited_text(text: &str, sources: &[CitedFinding], max_characters: i32) -> Result<String, DraftError> {
    let footer = citation_footer(sources)?;
    let body = text.strip_suffix(&footer).ok_or(DraftError::InvalidEdit)?;
    let limit = (max_characters as usize).saturating_sub(footer.chars().count());
    render(body, &footer, limit).ok_or(DraftError::InvalidEdit)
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
    fn editing_preserves_exact_citations_and_counts_the_entire_post() {
        use crate::events::evidence::Finding;
        let url = "https://example.org/source#evidence";
        let sources = [CitedFinding {
            finding: Finding {
                material_id: 5,
                role: SourceRole::Primary,
                origin_id: None,
            },
            article_url: url.into(),
        }];
        let text = format!("🚀\n\n{url}");
        let limit = text.chars().count() as i32;
        assert_eq!(edited_text(&text, &sources, limit).unwrap(), text);
        assert!(edited_text(&text, &sources, limit - 1).is_err());
        for invalid in [
            text.replace("#evidence", ""),
            format!("\n\n{url}"),
            format!("See www.example.org\n\n{url}"),
        ] {
            assert!(matches!(
                edited_text(&invalid, &sources, 100),
                Err(DraftError::InvalidEdit)
            ));
        }
    }

    #[test]
    fn enforces_the_body_budget_in_unicode_characters_without_truncation() {
        assert_eq!(
            render("  Пуск 🚀  ", "\n\nhttps://example.org", 6).unwrap(),
            "Пуск 🚀\n\nhttps://example.org"
        );
        assert!(render("Пуск 🚀!", "", 6).is_none());
        for body in [" ", "x\0y", "a\rb", "HTTPS://elsewhere.example", "www.example.org"] {
            assert!(render(body, "", 100).is_none());
        }
    }
}
