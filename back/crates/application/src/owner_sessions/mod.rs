use std::future::Future;

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

pub mod password;

pub const SESSION_LIFETIME_SECONDS: i32 = 24 * 60 * 60;
pub type SessionDigest = [u8; 32];

pub trait SessionStore {
    fn owner_password_hash(&self) -> impl Future<Output = Result<Option<String>>> + Send;

    // Return false if the owner password changed since it was verified.
    fn create_session(
        &self,
        password_hash: &str,
        digest: &SessionDigest,
        lifetime_seconds: i32,
    ) -> impl Future<Output = Result<bool>> + Send;

    fn session_is_active(&self, digest: &SessionDigest) -> impl Future<Output = Result<bool>> + Send;
    fn revoke_session(&self, digest: &SessionDigest) -> impl Future<Output = Result<()>> + Send;
}

#[derive(Clone)]
pub struct OwnerSessions<S> {
    store: S,
}

impl<S: SessionStore> OwnerSessions<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    pub async fn sign_in(&self, password: String) -> Result<Option<String>> {
        if !password::has_valid_length(&password) {
            return Ok(None);
        }
        let Some(hash) = self.store.owner_password_hash().await? else {
            return Ok(None);
        };
        let hash = tokio::task::spawn_blocking(move || {
            password::verify(&password, &hash).map(|verified| verified.then_some(hash))
        })
        .await
        .context("Password verification task failed")??;
        let Some(hash) = hash else {
            return Ok(None);
        };

        let mut secret = [0; 32];
        getrandom::fill(&mut secret).context("Could not generate session token")?;
        let digest = Sha256::digest(secret).into();
        let created = self
            .store
            .create_session(&hash, &digest, SESSION_LIFETIME_SECONDS)
            .await?;
        Ok(created.then(|| hex::encode(secret)))
    }

    pub async fn is_active(&self, token: &str) -> Result<bool> {
        let Some(digest) = token_digest(token) else {
            return Ok(false);
        };
        self.store.session_is_active(&digest).await
    }

    pub async fn sign_out(&self, token: &str) -> Result<()> {
        if let Some(digest) = token_digest(token) {
            self.store.revoke_session(&digest).await?;
        }
        Ok(())
    }
}

fn token_digest(token: &str) -> Option<SessionDigest> {
    let mut secret = [0; 32];
    hex::decode_to_slice(token, &mut secret).ok()?;
    Some(Sha256::digest(secret).into())
}
