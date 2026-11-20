use anyhow::{Context, Result};
use izvod_application::owner_sessions::{SessionDigest, SessionStore};

use super::Postgres;

impl Postgres {
    pub async fn set_owner_password(&self, password_hash: &str) -> Result<()> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .context("Could not start owner password change")?;
        sqlx::query(
            "INSERT INTO izvod.owner_credentials (password_hash) VALUES ($1)
             ON CONFLICT (singleton) DO UPDATE SET password_hash = EXCLUDED.password_hash",
        )
        .bind(password_hash)
        .execute(&mut *transaction)
        .await
        .context("Could not save owner credentials")?;

        sqlx::query("DELETE FROM izvod.owner_sessions")
            .execute(&mut *transaction)
            .await
            .context("Could not revoke owner sessions")?;
        transaction
            .commit()
            .await
            .context("Could not commit owner password change")
    }
}

impl SessionStore for Postgres {
    async fn owner_password_hash(&self) -> Result<Option<String>> {
        sqlx::query_scalar("SELECT password_hash FROM izvod.owner_credentials WHERE singleton")
            .fetch_optional(&self.pool)
            .await
            .context("Could not load owner credentials")
    }

    async fn create_session(&self, password_hash: &str, digest: &SessionDigest, lifetime_seconds: i32) -> Result<bool> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .context("Could not start owner session creation")?;
        // Lock the credential row so password changes cannot race with session creation.
        let result = sqlx::query(
            "INSERT INTO izvod.owner_sessions (token_digest, expires_at)
             SELECT $2, statement_timestamp() + $3::integer * INTERVAL '1 second'
             FROM izvod.owner_credentials WHERE singleton AND password_hash = $1 FOR UPDATE",
        )
        .bind(password_hash)
        .bind(digest.as_slice())
        .bind(lifetime_seconds)
        .execute(&mut *transaction)
        .await
        .context("Could not create owner session")?;
        if result.rows_affected() == 0 {
            return Ok(false);
        }

        sqlx::query("DELETE FROM izvod.owner_sessions WHERE expires_at <= statement_timestamp()")
            .execute(&mut *transaction)
            .await
            .context("Could not remove expired owner sessions")?;
        transaction
            .commit()
            .await
            .context("Could not commit owner session creation")?;
        Ok(true)
    }

    async fn session_is_active(&self, digest: &SessionDigest) -> Result<bool> {
        sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT FROM izvod.owner_sessions WHERE token_digest = $1 AND expires_at > statement_timestamp()
             )",
        )
        .bind(digest.as_slice())
        .fetch_one(&self.pool)
        .await
        .context("Could not check owner session")
    }

    async fn revoke_session(&self, digest: &SessionDigest) -> Result<()> {
        sqlx::query("DELETE FROM izvod.owner_sessions WHERE token_digest = $1")
            .bind(digest.as_slice())
            .execute(&self.pool)
            .await
            .context("Could not revoke owner session")?;
        Ok(())
    }
}
