use anyhow::Result;
use izvod_adapters::postgres::{Postgres, QueuedDispatch};
use izvod_application::delivery::{Publisher, dispatch};

pub(super) async fn publish_next(database: &Postgres, bot: &impl Publisher) -> Result<bool> {
    let pending = match database.take_queued_delivery().await? {
        QueuedDispatch::Idle => return Ok(false),
        QueuedDispatch::Discarded => return Ok(true),
        QueuedDispatch::Ready(pending) => pending,
    };
    let attempt_id = pending.delivery.attempt_id;
    if let Err(error) = dispatch(database, bot, pending).await {
        tracing::warn!(attempt_id, ?error, "Scheduled Telegram publication failed");
    }
    Ok(true)
}
