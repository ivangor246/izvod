use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use izvod_adapters::postgres::Postgres;
use izvod_application::channels::ChannelStore;
use izvod_domain::evidence::{EvidencePolicy, EvidenceScore};
use serde::{Deserialize, Serialize};

use super::internal_error;

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum PolicyRequest {
    Object {
        #[serde(flatten)]
        policy: PolicyBody,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum PolicyBody {
    PrimaryOrCorroborated {},
    TwoIndependentSources {},
    MinimumScore { percent: u8 },
}

impl From<EvidencePolicy> for PolicyBody {
    fn from(policy: EvidencePolicy) -> Self {
        match policy {
            EvidencePolicy::PrimaryOrCorroborated => Self::PrimaryOrCorroborated {},
            EvidencePolicy::TwoIndependentSources => Self::TwoIndependentSources {},
            EvidencePolicy::MinimumScore(score) => Self::MinimumScore {
                percent: score.percent(),
            },
        }
    }
}

impl PolicyBody {
    fn into_policy(self) -> Result<EvidencePolicy, StatusCode> {
        match self {
            Self::PrimaryOrCorroborated {} => Ok(EvidencePolicy::PrimaryOrCorroborated),
            Self::TwoIndependentSources {} => Ok(EvidencePolicy::TwoIndependentSources),
            Self::MinimumScore { percent } => EvidenceScore::from_percent(percent)
                .map(EvidencePolicy::MinimumScore)
                .ok_or(StatusCode::UNPROCESSABLE_ENTITY),
        }
    }
}

pub(super) async fn fetch(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
) -> Result<Json<PolicyBody>, StatusCode> {
    let policy = database.evidence_policy(id).await.map_err(internal_error)?;
    Ok(Json(policy.ok_or(StatusCode::NOT_FOUND)?.into()))
}

pub(super) async fn update(
    State(database): State<Postgres>,
    Path(id): Path<i32>,
    Json(PolicyRequest::Object { policy }): Json<PolicyRequest>,
) -> Result<Json<PolicyBody>, StatusCode> {
    let policy = database
        .update_evidence_policy(id, policy.into_policy()?)
        .await
        .map_err(internal_error)?;
    Ok(Json(policy.ok_or(StatusCode::NOT_FOUND)?.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: &[u8]) -> Result<EvidencePolicy, StatusCode> {
        let Json(PolicyRequest::Object { policy }) =
            Json::<PolicyRequest>::from_bytes(input).map_err(|error| error.status())?;
        policy.into_policy()
    }

    #[test]
    fn score_limits_are_inclusive() {
        for percent in [0, 100] {
            let body = format!(r#"{{"mode":"minimum_score","percent":{percent}}}"#);
            let policy = EvidencePolicy::MinimumScore(EvidenceScore::from_percent(percent).unwrap());
            assert_eq!(parse(body.as_bytes()), Ok(policy));
        }
    }

    #[test]
    fn rejects_invalid_policy_shapes_and_scores() {
        for body in [
            r#"{"mode":"minimum_score"}"#,
            r#"{"mode":"minimum_score","percent":101}"#,
            r#"{"mode":"minimum_score","percent":-1}"#,
            r#"{"mode":"two_independent_sources","percent":80}"#,
            r#"{"mode":"unknown"}"#,
            r#"["minimum_score",80]"#,
        ] {
            assert_eq!(parse(body.as_bytes()), Err(StatusCode::UNPROCESSABLE_ENTITY), "{body}");
        }
    }
}
