use std::time::Duration;

use anyhow::{Result, anyhow};
use izvod_adapters::postgres::{Postgres, PreparationLease};
use izvod_application::events::PreparedEvent;
use izvod_application::events::drafts::{DraftWriter, compose};
use izvod_application::events::evidence::{EvidenceChecker, analyze_event};
use tokio::time::timeout;

async fn prepare(
    database: &Postgres,
    models: &(impl EvidenceChecker + DraftWriter),
    lease: &PreparationLease,
) -> Result<PreparedEvent> {
    if lease.needs_evidence {
        analyze_event(database, models, lease.channel_id, lease.event_id)
            .await
            .map(PreparedEvent::Evidence)
            .map_err(|error| anyhow!("Evidence check failed: {error:?}"))
    } else {
        compose(database, models, lease.channel_id, lease.event_id, 0)
            .await
            .map(|version| PreparedEvent::Draft(Box::new(version)))
            .map_err(|error| anyhow!("Draft generation failed: {error:?}"))
    }
}

pub(super) async fn prepare_next(
    database: &Postgres,
    models: &(impl EvidenceChecker + DraftWriter),
    has_credential_store: bool,
) -> Result<bool> {
    let Some(lease) = database.claim_preparation(has_credential_store).await? else {
        return Ok(false);
    };
    let result = match timeout(Duration::from_secs(90), prepare(database, models, &lease)).await {
        Ok(Ok(result)) => Some(result),
        Ok(Err(error)) => {
            tracing::warn!(event_id = lease.event_id, %error, "Background event preparation failed");
            None
        }
        Err(_) => {
            tracing::warn!(event_id = lease.event_id, "Background event preparation timed out");
            None
        }
    };
    database.finish_preparation(lease, result.as_ref()).await
}

#[cfg(test)]
mod tests;
