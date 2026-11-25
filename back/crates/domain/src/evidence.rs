#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EvidenceScore(u8);

impl EvidenceScore {
    pub fn percent(self) -> u8 {
        self.0
    }

    pub fn from_percent(percent: u8) -> Option<Self> {
        (percent <= 100).then_some(Self(percent))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EvidencePolicy {
    #[default]
    PrimaryOrCorroborated,
    TwoIndependentSources,
    MinimumScore(EvidenceScore),
}

pub struct SupportingSource {
    /// Reports derived from the same original reporting share an origin ID.
    pub origin_id: Option<i64>,
    pub is_primary: bool,
    pub is_authoritative_for_channel: bool,
}

pub struct DraftEvidence<'a> {
    pub supporting_sources: &'a [SupportingSource],
    pub has_material_contradiction: bool,
    pub model_score: Option<EvidenceScore>,
}

impl EvidencePolicy {
    pub fn accepts(self, evidence: &DraftEvidence<'_>) -> bool {
        let sources = evidence.supporting_sources;
        if sources.is_empty() || evidence.has_material_contradiction {
            return false;
        }
        if sources.iter().any(|source| source.is_authoritative_for_channel) {
            return true;
        }
        match self {
            Self::PrimaryOrCorroborated => sources.iter().any(|source| source.is_primary) || corroborated(sources),
            Self::TwoIndependentSources => corroborated(sources),
            Self::MinimumScore(minimum) => evidence.model_score.is_some_and(|score| score >= minimum),
        }
    }
}

fn corroborated(sources: &[SupportingSource]) -> bool {
    let mut origins = sources.iter().filter_map(|source| source.origin_id);
    let Some(first) = origins.next() else { return false };
    origins.any(|origin| origin != first)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: SupportingSource = SupportingSource {
        origin_id: Some(1),
        is_primary: false,
        is_authoritative_for_channel: false,
    };

    fn evidence(sources: &[SupportingSource]) -> DraftEvidence<'_> {
        DraftEvidence {
            supporting_sources: sources,
            has_material_contradiction: false,
            model_score: None,
        }
    }

    #[test]
    fn primary_source_satisfies_default_policy() {
        let sources = [SupportingSource {
            is_primary: true,
            ..REPORT
        }];
        assert!(EvidencePolicy::default().accepts(&evidence(&sources)));
        assert!(!EvidencePolicy::TwoIndependentSources.accepts(&evidence(&sources)));
    }

    #[test]
    fn corroboration_requires_two_distinct_known_origins() {
        let unknown_origin = SupportingSource {
            origin_id: None,
            ..REPORT
        };
        let mut reports = [REPORT, REPORT, unknown_origin];
        for policy in [EvidencePolicy::default(), EvidencePolicy::TwoIndependentSources] {
            assert!(!policy.accepts(&evidence(&reports)));
        }
        reports[2].origin_id = Some(2);
        for policy in [EvidencePolicy::default(), EvidencePolicy::TwoIndependentSources] {
            assert!(policy.accepts(&evidence(&reports)));
        }
    }

    #[test]
    fn score_policy_requires_a_source_and_a_score_at_or_above_threshold() {
        let policy = EvidencePolicy::MinimumScore(EvidenceScore::from_percent(80).unwrap());
        let mut draft = evidence(&[REPORT]);
        assert!(!policy.accepts(&draft));
        draft.model_score = EvidenceScore::from_percent(79);
        assert!(!policy.accepts(&draft));
        draft.model_score = EvidenceScore::from_percent(80);
        assert!(policy.accepts(&draft));
        draft.model_score = EvidenceScore::from_percent(100);
        assert!(policy.accepts(&draft));
        draft.supporting_sources = &[];
        assert!(!policy.accepts(&draft));
        assert!(EvidenceScore::from_percent(101).is_none());
    }

    #[test]
    fn authoritative_source_satisfies_each_policy_unless_evidence_conflicts() {
        let sources = [SupportingSource {
            is_authoritative_for_channel: true,
            ..REPORT
        }];
        for policy in [
            EvidencePolicy::default(),
            EvidencePolicy::TwoIndependentSources,
            EvidencePolicy::MinimumScore(EvidenceScore::from_percent(100).unwrap()),
        ] {
            let mut draft = evidence(&sources);
            assert!(policy.accepts(&draft));
            draft.has_material_contradiction = true;
            assert!(!policy.accepts(&draft));
        }
    }
}
