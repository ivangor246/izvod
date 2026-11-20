use anyhow::{Context, Result};
use argon2::Argon2;
use argon2::password_hash::PasswordHasher;

pub fn hash(password: &str) -> Result<String> {
    let hash = Argon2::default()
        .hash_password(password.as_bytes())
        .context("Could not hash owner password")?;
    Ok(hash.to_string())
}

#[cfg(test)]
mod tests {
    use argon2::password_hash::PasswordVerifier;
    use argon2::{Argon2, PasswordHash};

    use super::hash;

    #[test]
    fn hashes_are_salted_and_verifiable() -> anyhow::Result<()> {
        let password = "a test passphrase";
        let first = hash(password)?;
        let second = hash(password)?;

        assert_ne!(first, second);
        assert!(first.starts_with("$argon2id$"));
        Argon2::default().verify_password(password.as_bytes(), &PasswordHash::new(&first)?)?;
        Ok(())
    }
}
