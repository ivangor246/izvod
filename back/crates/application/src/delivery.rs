use std::future::Future;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::telegram::DestinationError;

#[derive(Debug, Deserialize, Serialize)]
pub struct Delivery {
    pub attempt_id: i64,
    pub version: i64,
    pub chat_id: i64,
    pub bot_id: i64,
    #[serde(flatten)]
    pub status: DeliveryStatus,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DeliveryStatus {
    Queued,
    Unconfirmed,
    Sent { message_id: i64 },
    NotSent,
}

#[derive(Clone, Copy)]
pub struct ExpectedPublication {
    pub version: i64,
    pub chat_id: i64,
    pub bot_id: i64,
}

pub struct PendingDelivery {
    pub delivery: Delivery,
    pub text: String,
}

pub enum Reservation {
    New(PendingDelivery),
    Published(Delivery),
    Missing,
    Conflict(&'static str),
}

pub trait DeliveryStore {
    type Guard: DeliveryGuard + Send;

    fn reserve(
        &self,
        channel: i32,
        event: i64,
        expected: ExpectedPublication,
    ) -> impl Future<Output = Result<Reservation>> + Send;
    fn lock_attempt(&self, attempt: i64) -> impl Future<Output = Result<Option<Self::Guard>>> + Send;
}

pub trait DeliveryGuard {
    fn finish(self, message_id: Option<i64>) -> impl Future<Output = Result<Delivery>> + Send;
}

pub trait Publisher {
    type Bot: PreparedBot + Send;

    fn prepare(&self, bot_id: i64) -> impl Future<Output = Result<Self::Bot, PreparationError>> + Send;
}

pub trait PreparedBot {
    fn send(&self, chat: i64, text: &str) -> impl Future<Output = Result<i64, SendError>> + Send;
}

#[derive(Debug)]
pub enum PreparationError {
    Credential(DestinationError),
    DifferentBot,
}

#[derive(Debug)]
pub enum SendError {
    Rejected,
    Unconfirmed,
}

#[derive(Debug)]
pub enum DeliveryError {
    Missing,
    Conflict(&'static str),
    Prepare(PreparationError),
    Send(SendError),
    Storage(anyhow::Error),
}

pub async fn publish(
    store: &impl DeliveryStore,
    publisher: &impl Publisher,
    channel: i32,
    event: i64,
    expected: ExpectedPublication,
) -> Result<Delivery, DeliveryError> {
    let pending = match store
        .reserve(channel, event, expected)
        .await
        .map_err(DeliveryError::Storage)?
    {
        Reservation::New(pending) => pending,
        Reservation::Published(receipt) => return Ok(receipt),
        Reservation::Missing => return Err(DeliveryError::Missing),
        Reservation::Conflict(reason) => return Err(DeliveryError::Conflict(reason)),
    };
    dispatch(store, publisher, pending).await
}

pub async fn dispatch(
    store: &impl DeliveryStore,
    publisher: &impl Publisher,
    PendingDelivery { delivery, text }: PendingDelivery,
) -> Result<Delivery, DeliveryError> {
    let bot = publisher.prepare(delivery.bot_id).await;
    let guard = store
        .lock_attempt(delivery.attempt_id)
        .await
        .map_err(DeliveryError::Storage)?
        .ok_or(DeliveryError::Conflict("Attempt already resolved"))?;
    let outcome = match bot {
        Ok(bot) => bot.send(delivery.chat_id, &text).await.map_err(DeliveryError::Send),
        Err(error) => Err(DeliveryError::Prepare(error)),
    };
    match outcome {
        Ok(id) => guard.finish(Some(id)).await.map_err(DeliveryError::Storage),
        Err(error @ DeliveryError::Send(SendError::Unconfirmed)) => Err(error),
        Err(error) => {
            guard.finish(None).await.map_err(DeliveryError::Storage)?;
            Err(error)
        }
    }
}
