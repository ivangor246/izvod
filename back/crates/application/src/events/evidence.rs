use std::future::Future;

use anyhow::Result;
use izvod_domain::evidence::{DraftEvidence, EvidencePolicy, EvidenceScore, SupportingSource};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::model_settings::{ModelError, ModelSelection, ModelSettingsStore};

pub const MAX_REPORTS: usize = 8;

pub struct Article {
    pub id: i64,
    pub article_url: String,
    pub title: Option<String>,
    pub body: Option<String>,
    pub published_at: Option<Timestamp>,
}

pub struct EvidenceSample {
    pub articles: Vec<Article>,
    pub total_materials: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceRole {
    Primary,
    Supporting,
    Contradicting,
    Inconclusive,
}

impl SourceRole {
    pub(super) fn supports(self) -> bool {
        matches!(self, Self::Primary | Self::Supporting)
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub material_id: i64,
    pub role: SourceRole,
    pub origin_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceAnalysis {
    pub claim: String,
    pub reason: String,
    pub score: Option<u8>,
    pub findings: Vec<Finding>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitedFinding {
    #[serde(flatten)]
    pub finding: Finding,
    pub article_url: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceReport {
    pub claim: String,
    pub reason: String,
    pub score: Option<u8>,
    pub sources: Vec<CitedFinding>,
    pub provider: String,
    pub model: String,
    pub checked_at: Timestamp,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventEvidence {
    pub report: EvidenceReport,
    pub total_materials: i64,
    pub policy_accepted: bool,
    pub authoritative_material_ids: Vec<i64>,
}

impl EvidenceReport {
    pub fn evaluate(
        self,
        policy: EvidencePolicy,
        total_materials: i64,
        authoritative_material_ids: Vec<i64>,
    ) -> EventEvidence {
        let sources: Vec<_> = self
            .sources
            .iter()
            .map(|source| &source.finding)
            .filter(|source| source.role.supports())
            .map(|source| SupportingSource {
                origin_id: source.origin_id,
                is_primary: source.role == SourceRole::Primary,
                is_authoritative_for_channel: authoritative_material_ids.contains(&source.material_id),
            })
            .collect();
        let evidence = DraftEvidence {
            supporting_sources: &sources,
            has_material_contradiction: self.sources.iter().any(|s| s.finding.role == SourceRole::Contradicting),
            model_score: self.score.and_then(EvidenceScore::from_percent),
        };
        let complete = self.sources.len() as i64 == total_materials;
        EventEvidence {
            policy_accepted: complete && policy.accepts(&evidence),
            total_materials,
            report: self,
            authoritative_material_ids,
        }
    }
}

impl EvidenceAnalysis {
    fn into_report(
        mut self,
        mut citations: Vec<(i64, String)>,
        model: &ModelSelection,
        checked_at: Timestamp,
    ) -> Result<EvidenceReport, ModelError> {
        let valid_text = |text: &str| !text.trim().is_empty() && !text.contains('\0') && text.chars().count() <= 1000;
        if !valid_text(&self.claim) || !valid_text(&self.reason) || self.score.is_some_and(|v| v > 100) {
            return Err(ModelError::Provider);
        }
        self.findings.sort_unstable_by_key(|s| s.material_id);
        citations.sort_unstable_by_key(|(id, _)| *id);
        if self.findings.len() != citations.len()
            || !self
                .findings
                .iter()
                .zip(&citations)
                .all(|(source, (id, _))| source.material_id == *id)
        {
            return Err(ModelError::Provider);
        }
        for source in &self.findings {
            if let Some(origin) = source.origin_id
                && (!source.role.supports()
                    || !self
                        .findings
                        .iter()
                        .any(|s| s.material_id == origin && s.role.supports() && s.origin_id == Some(origin)))
            {
                return Err(ModelError::Provider);
            }
        }
        let sources = self
            .findings
            .into_iter()
            .zip(citations)
            .map(|(finding, (_, article_url))| CitedFinding { finding, article_url })
            .collect();
        Ok(EvidenceReport {
            claim: self.claim.trim().into(),
            reason: self.reason.trim().into(),
            score: self.score,
            sources,
            provider: model.provider.as_str().into(),
            model: model.model().into(),
            checked_at,
        })
    }
}

pub trait EvidenceChecker {
    fn check(
        &self,
        model: &ModelSelection,
        articles: Vec<Article>,
    ) -> impl Future<Output = Result<EvidenceAnalysis, ModelError>> + Send;
}

pub trait EvidenceStore {
    fn evidence_sample(&self, channel: i32, event: i64) -> impl Future<Output = Result<Option<EvidenceSample>>> + Send;
    /// Evaluates the saved report against current settings, or returns None if event membership changed.
    fn save_evidence(
        &self,
        channel: i32,
        event: i64,
        total: i64,
        report: &EvidenceReport,
    ) -> impl Future<Output = Result<Option<EventEvidence>>> + Send;
    fn saved_evidence(&self, channel: i32, event: i64) -> impl Future<Output = Result<Option<EventEvidence>>> + Send;
}

#[derive(Debug)]
pub enum EvidenceError {
    MissingEvent,
    MissingModel,
    MembershipChanged,
    Model(ModelError),
    Storage(anyhow::Error),
}

pub async fn check_event(
    store: &(impl EvidenceStore + ModelSettingsStore),
    checker: &impl EvidenceChecker,
    channel: i32,
    event: i64,
) -> Result<EventEvidence, EvidenceError> {
    let checked = analyze_event(store, checker, channel, event).await?;
    store
        .save_evidence(channel, event, checked.total_materials, &checked.report)
        .await
        .map_err(EvidenceError::Storage)?
        .ok_or(EvidenceError::MembershipChanged)
}

pub struct CheckedEvidence {
    pub total_materials: i64,
    pub report: EvidenceReport,
}

pub async fn analyze_event(
    store: &(impl EvidenceStore + ModelSettingsStore),
    checker: &impl EvidenceChecker,
    channel: i32,
    event: i64,
) -> Result<CheckedEvidence, EvidenceError> {
    let sample = store
        .evidence_sample(channel, event)
        .await
        .map_err(EvidenceError::Storage)?
        .ok_or(EvidenceError::MissingEvent)?;
    let model = store
        .model_selection()
        .await
        .map_err(EvidenceError::Storage)?
        .ok_or(EvidenceError::MissingModel)?;
    let citations = sample.articles.iter().map(|s| (s.id, s.article_url.clone())).collect();
    let checked_at = Timestamp::now();
    let analysis = checker
        .check(&model, sample.articles)
        .await
        .map_err(EvidenceError::Model)?;
    let report = analysis
        .into_report(citations, &model, checked_at)
        .map_err(EvidenceError::Model)?;
    Ok(CheckedEvidence {
        total_materials: sample.total_materials,
        report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(origins: [Option<i64>; 2], role: SourceRole) -> Result<EvidenceReport, ModelError> {
        let model = ModelSelection::parse("ollama", "fixture").unwrap();
        let analysis = EvidenceAnalysis {
            claim: "Event took place".into(),
            reason: "Compared both reports".into(),
            score: Some(90),
            findings: vec![
                Finding {
                    material_id: 2,
                    role,
                    origin_id: origins[1],
                },
                Finding {
                    material_id: 1,
                    role: SourceRole::Supporting,
                    origin_id: origins[0],
                },
            ],
        };
        analysis.into_report(
            vec![(2, "second".into()), (1, "first".into())],
            &model,
            Timestamp::UNIX_EPOCH,
        )
    }

    #[test]
    fn policy_counts_independent_origins_and_requires_full_coverage() {
        let policy = EvidencePolicy::TwoIndependentSources;
        let checked = report([Some(1), Some(2)], SourceRole::Supporting)
            .unwrap()
            .evaluate(policy, 2, vec![]);
        assert!(checked.policy_accepted);
        assert_eq!(checked.report.sources[0].article_url, "first");
        assert!(!checked.report.evaluate(policy, 3, vec![]).policy_accepted);
        for origin in [Some(1), None] {
            assert!(
                !report([Some(1), origin], SourceRole::Supporting)
                    .unwrap()
                    .evaluate(policy, 2, vec![])
                    .policy_accepted
            );
        }
        let high_score = EvidencePolicy::MinimumScore(EvidenceScore::from_percent(80).unwrap());
        assert!(
            !report([Some(1), None], SourceRole::Contradicting)
                .unwrap()
                .evaluate(high_score, 2, vec![])
                .policy_accepted
        );
    }

    #[test]
    fn authoritative_sources_must_support_the_claim_and_cannot_override_review() {
        let policy = EvidencePolicy::TwoIndependentSources;
        let evaluate = |role, total, authoritative| {
            report([None, None], role)
                .unwrap()
                .evaluate(policy, total, authoritative)
                .policy_accepted
        };
        assert!(evaluate(SourceRole::Supporting, 2, vec![2]));
        assert!(!evaluate(SourceRole::Supporting, 3, vec![2]));
        assert!(!evaluate(SourceRole::Inconclusive, 2, vec![2]));
        assert!(!evaluate(SourceRole::Contradicting, 2, vec![1]));
    }

    #[test]
    fn rejects_unknown_origins_circular_references_and_unsupported_origin_claims() {
        assert!(report([Some(1), Some(9)], SourceRole::Supporting).is_err());
        assert!(report([Some(2), Some(1)], SourceRole::Supporting).is_err());
        assert!(report([Some(1), Some(1)], SourceRole::Inconclusive).is_err());
    }

    #[test]
    fn rejects_missing_duplicate_and_invented_source_ids() {
        let model = ModelSelection::parse("ollama", "fixture").unwrap();
        for ids in [vec![1], vec![1, 1], vec![1, 3]] {
            let analysis = EvidenceAnalysis {
                claim: "Claim".into(),
                reason: "Reason".into(),
                score: None,
                findings: ids
                    .into_iter()
                    .map(|material_id| Finding {
                        material_id,
                        role: SourceRole::Inconclusive,
                        origin_id: None,
                    })
                    .collect(),
            };
            let citations = vec![(1, "first".into()), (2, "second".into())];
            assert!(analysis.into_report(citations, &model, Timestamp::UNIX_EPOCH).is_err());
        }
    }
}
