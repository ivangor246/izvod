use anyhow::{Context, Result, anyhow};
use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use izvod_application::credentials::CredentialId;
use zeroize::Zeroizing;

use super::{Postgres, optional_env};

struct CredentialKey(RandomizedNonceKey);

impl CredentialKey {
    fn from_hex(encoded: &str) -> Result<Self> {
        let mut bytes = Zeroizing::new([0u8; 32]);
        hex::decode_to_slice(encoded, bytes.as_mut())
            .map_err(|_| anyhow!("IZVOD_MASTER_KEY must contain 64 hexadecimal digits"))?;
        RandomizedNonceKey::new(&AES_256_GCM, bytes.as_ref())
            .map(Self)
            .map_err(|_| anyhow!("Could not initialize credential encryption"))
    }

    fn seal(&self, integration: CredentialId, secret: String) -> Result<Vec<u8>> {
        let mut bytes = secret.into_bytes();
        let nonce = self
            .0
            .seal_in_place_append_tag(Aad::from(integration.as_str()), &mut bytes)
            .map_err(|_| anyhow!("Could not encrypt credential"))?;
        bytes.extend_from_slice(nonce.as_ref());
        Ok(bytes)
    }

    fn open(&self, integration: CredentialId, bytes: Vec<u8>) -> Result<Zeroizing<Vec<u8>>> {
        let mut bytes = Zeroizing::new(bytes);
        let (sealed, nonce) = bytes
            .split_last_chunk_mut::<NONCE_LEN>()
            .context("Invalid encrypted credential")?;
        let plaintext = self
            .0
            .open_in_place(Nonce::from(&*nonce), Aad::from(integration.as_str()), sealed)
            .map_err(|_| anyhow!("Could not authenticate encrypted credential"))?;
        let len = plaintext.len();
        bytes.truncate(len);
        Ok(bytes)
    }
}

pub struct CredentialStore {
    database: Postgres,
    key: CredentialKey,
}

impl CredentialStore {
    pub fn from_env(database: Postgres) -> Result<Option<Self>> {
        let Some(encoded) = optional_env("IZVOD_MASTER_KEY")?.filter(|value| !value.is_empty()) else {
            return Ok(None);
        };
        let key = CredentialKey::from_hex(&Zeroizing::new(encoded))?;
        Ok(Some(Self { database, key }))
    }

    pub async fn save(&self, integration: CredentialId, secret: String) -> Result<()> {
        let ciphertext = self.key.seal(integration, secret)?;
        sqlx::query(
            "INSERT INTO izvod.integration_credentials (integration, ciphertext) VALUES ($1, $2)
             ON CONFLICT (integration) DO UPDATE SET ciphertext = EXCLUDED.ciphertext",
        )
        .bind(integration.as_str())
        .bind(ciphertext)
        .execute(&self.database.pool)
        .await?;
        Ok(())
    }

    pub async fn load(&self, integration: CredentialId) -> Result<Option<Zeroizing<Vec<u8>>>> {
        let row = sqlx::query_scalar("SELECT ciphertext FROM izvod.integration_credentials WHERE integration = $1")
            .bind(integration.as_str())
            .fetch_optional(&self.database.pool)
            .await?;
        row.map(|bytes| self.key.open(integration, bytes)).transpose()
    }

    pub async fn remove(&self, integration: CredentialId) -> Result<()> {
        sqlx::query("DELETE FROM izvod.integration_credentials WHERE integration = $1")
            .bind(integration.as_str())
            .execute(&self.database.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authenticates_the_credential_and_its_integration() -> Result<()> {
        let key = CredentialKey::from_hex(&"ab".repeat(32))?;
        let other = CredentialKey::from_hex(&"cd".repeat(32))?;
        let sealed = key.seal(CredentialId::BraveSearch, "test-token".into())?;
        assert_ne!(sealed, key.seal(CredentialId::BraveSearch, "test-token".into())?);
        assert_eq!(&**key.open(CredentialId::BraveSearch, sealed.clone())?, b"test-token");
        assert!(key.open(CredentialId::OpenAi, sealed.clone()).is_err());
        assert!(other.open(CredentialId::BraveSearch, sealed.clone()).is_err());
        assert!(key.open(CredentialId::BraveSearch, vec![0; NONCE_LEN - 1]).is_err());
        let mut changed = sealed;
        changed[0] ^= 1;
        assert!(key.open(CredentialId::BraveSearch, changed).is_err());
        Ok(())
    }

    #[test]
    fn ciphertext_is_bound_to_each_integration() -> Result<()> {
        let key = CredentialKey::from_hex(&"ab".repeat(32))?;
        for owner in CredentialId::ALL {
            let sealed = key.seal(owner, "fixture-key".into())?;
            for id in CredentialId::ALL {
                assert_eq!(key.open(id, sealed.clone()).is_ok(), id == owner);
            }
        }
        Ok(())
    }

    #[test]
    fn rejects_invalid_master_keys_without_echoing_them() {
        for value in ["private".to_owned(), "z".repeat(64), "ab".repeat(33)] {
            let error = CredentialKey::from_hex(&value).err().unwrap();
            assert!(!error.to_string().contains(&value));
        }
    }
}
