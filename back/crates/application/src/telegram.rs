use std::future::Future;

use anyhow::Result;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ChatReference {
    Id(i64),
    Username(String),
}

impl ChatReference {
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Id(id) => *id < 0,
            Self::Username(name) => name
                .strip_prefix('@')
                .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')),
        }
    }
}

#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct TelegramDestination {
    pub chat_id: i64,
    pub title: String,
    pub bot_id: i64,
    pub verified_at: Timestamp,
}

#[derive(Debug, Serialize)]
pub struct DestinationSettings {
    pub destination: Option<TelegramDestination>,
}

#[derive(Debug)]
pub enum DestinationError {
    MissingChannel,
    Changed,
    InvalidChat,
    MissingCredential,
    InvalidCredential,
    CannotPost,
    Provider,
    Storage(anyhow::Error),
}

pub trait TelegramVerifier {
    fn verify(
        &self,
        chat: &ChatReference,
    ) -> impl Future<Output = Result<TelegramDestination, DestinationError>> + Send;
}

pub trait DestinationStore {
    fn telegram_settings(&self, channel: i32) -> impl Future<Output = Result<Option<DestinationSettings>>> + Send;
    fn replace_destination(
        &self,
        channel: i32,
        expected: &DestinationSettings,
        destination: Option<&TelegramDestination>,
    ) -> impl Future<Output = Result<bool>> + Send;
}

pub async fn set_destination(
    store: &impl DestinationStore,
    verifier: &impl TelegramVerifier,
    channel: i32,
    chat: Option<&ChatReference>,
) -> Result<DestinationSettings, DestinationError> {
    if chat.is_some_and(|chat| !chat.is_valid()) {
        return Err(DestinationError::InvalidChat);
    }
    let previous = store
        .telegram_settings(channel)
        .await
        .map_err(DestinationError::Storage)?
        .ok_or(DestinationError::MissingChannel)?;
    let destination = match chat {
        Some(chat) => Some(verifier.verify(chat).await?),
        None => None,
    };
    if !store
        .replace_destination(channel, &previous, destination.as_ref())
        .await
        .map_err(DestinationError::Storage)?
    {
        return Err(DestinationError::Changed);
    }
    Ok(DestinationSettings { destination })
}
