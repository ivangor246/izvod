use anyhow::{Context, Result};
use argon2::password_hash::{Error, PasswordHasher, PasswordVerifier};
use argon2::{Argon2, PasswordHash};

pub const PASSWORD_LENGTH: std::ops::RangeInclusive<usize> = 15..=128;

pub fn has_valid_length(password: &str) -> bool {
    PASSWORD_LENGTH.contains(&password.chars().count())
}

pub fn hash(password: &str) -> Result<String> {
    let hash = Argon2::default()
        .hash_password(password.as_bytes())
        .context("Could not hash owner password")?;
    Ok(hash.to_string())
}

pub(super) fn verify(password: &str, hash: &str) -> Result<bool> {
    let hash = PasswordHash::new(hash).context("Invalid stored owner password hash")?;
    match Argon2::default().verify_password(password.as_bytes(), &hash) {
        Ok(()) => Ok(true),
        Err(Error::PasswordInvalid) => Ok(false),
        Err(error) => Err(error).context("Could not verify owner password"),
    }
}

#[cfg(test)]
mod tests {
    use super::{hash, verify};

    #[test]
    fn hashes_are_salted_and_verifiable() -> anyhow::Result<()> {
        let password = "a test passphrase";
        let first = hash(password)?;
        let second = hash(password)?;

        assert_ne!(first, second);
        assert!(first.starts_with("$argon2id$"));
        assert!(verify(password, &first)?);
        assert!(!verify("a different passphrase", &first)?);
        Ok(())
    }
}
