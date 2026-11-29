use anyhow::Result;
use izvod_adapters::postgres::{Postgres, SlotCheck};
use izvod_application::delivery::{Publisher, dispatch};

pub(super) async fn publish_next(database: &Postgres, bot: &impl Publisher) -> Result<bool> {
    match database.claim_publication_slot().await? {
        SlotCheck::Idle => Ok(false),
        SlotCheck::Empty => Ok(true),
        SlotCheck::Reserved(pending) => {
            let attempt_id = pending.delivery.attempt_id;
            if let Err(error) = dispatch(database, bot, pending).await {
                tracing::warn!(attempt_id, ?error, "Scheduled Telegram publication failed");
            }
            Ok(true)
        }
    }
}
