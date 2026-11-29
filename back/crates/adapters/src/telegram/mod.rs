use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use izvod_application::credentials::CredentialId;
use izvod_application::telegram::{ChatReference, DestinationError, TelegramDestination, TelegramVerifier};
use jiff::Timestamp;
use reqwest::{Client, Url, redirect};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::postgres::CredentialStore;

#[derive(Clone)]
pub struct Telegram {
    client: Client,
    credentials: Option<Arc<CredentialStore>>,
}

#[derive(Deserialize)]
struct Bot {
    id: i64,
    is_bot: bool,
}

#[derive(Deserialize)]
struct Chat {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
    title: Option<String>,
}

#[derive(Deserialize)]
struct Member {
    user: Bot,
    status: String,
    can_post_messages: Option<bool>,
}

#[derive(Deserialize)]
struct Reply<T> {
    ok: bool,
    result: Option<T>,
}

impl Telegram {
    pub fn new(credentials: Option<Arc<CredentialStore>>) -> Result<Self> {
        let client = Client::builder()
            .timeout(Duration::from_secs(15))
            .redirect(redirect::Policy::none())
            .build()
            .context("Could not initialize the Telegram client")?;
        Ok(Self { client, credentials })
    }

    async fn call<T: DeserializeOwned>(&self, base: &Url, method: &str, data: Value) -> Result<T, DestinationError> {
        let mut url = base.clone();
        url.path_segments_mut().expect("Telegram uses HTTP").push(method);
        // Transport errors include the URL, which contains the bot token.
        let mut response = self
            .client
            .post(url)
            .header("Content-Type", "application/json")
            .body(data.to_string())
            .send()
            .await
            .map_err(|_| DestinationError::Provider)?;
        match response.status().as_u16() {
            200 => {}
            401 | 404 => return Err(DestinationError::InvalidCredential),
            400 | 403 if method != "getMe" => return Err(DestinationError::CannotPost),
            _ => return Err(DestinationError::Provider),
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| DestinationError::Provider)? {
            if chunk.len() > 1024 * 1024 - body.len() {
                return Err(DestinationError::Provider);
            }
            body.extend_from_slice(&chunk);
        }
        let reply: Reply<T> = serde_json::from_slice(&body).map_err(|_| DestinationError::Provider)?;
        reply.result.filter(|_| reply.ok).ok_or(DestinationError::Provider)
    }

    async fn verify_at(&self, base: &Url, reference: &ChatReference) -> Result<TelegramDestination, DestinationError> {
        let bot: Bot = self.call(base, "getMe", json!({})).await?;
        if !bot.is_bot || bot.id <= 0 {
            return Err(DestinationError::Provider);
        }
        let chat: Chat = self.call(base, "getChat", json!({"chat_id": reference})).await?;
        if chat.kind != "channel" {
            return Err(DestinationError::InvalidChat);
        }
        if chat.id >= 0 || matches!(reference, ChatReference::Id(id) if *id != chat.id) {
            return Err(DestinationError::Provider);
        }
        let title = chat
            .title
            .filter(|s| !s.trim().is_empty() && !s.contains('\0'))
            .ok_or(DestinationError::Provider)?;
        let member: Member = self
            .call(base, "getChatMember", json!({"chat_id": chat.id, "user_id": bot.id}))
            .await?;
        if member.user.id != bot.id || !member.user.is_bot {
            return Err(DestinationError::Provider);
        }
        if member.status != "creator" && !(member.status == "administrator" && member.can_post_messages == Some(true)) {
            return Err(DestinationError::CannotPost);
        }
        Ok(TelegramDestination {
            chat_id: chat.id,
            title,
            bot_id: bot.id,
            verified_at: Timestamp::now(),
        })
    }
}

impl TelegramVerifier for Telegram {
    async fn verify(&self, chat: &ChatReference) -> Result<TelegramDestination, DestinationError> {
        let store = self.credentials.as_ref().ok_or(DestinationError::MissingCredential)?;
        let token = store
            .load(CredentialId::Telegram)
            .await
            .map_err(DestinationError::Storage)?
            .ok_or(DestinationError::MissingCredential)?;
        let token = std::str::from_utf8(&token).map_err(|_| DestinationError::InvalidCredential)?;
        let mut base = Url::parse("https://api.telegram.org").expect("valid Telegram endpoint");
        base.path_segments_mut().unwrap().push(&format!("bot{token}"));
        self.verify_at(&base, chat).await
    }
}

#[cfg(test)]
mod tests;
