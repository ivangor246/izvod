use std::io::{self, IsTerminal};

use anyhow::{Context, Result, ensure};
use inquire::Password;
use izvod_adapters::password;

const MIN_PASSWORD_CHARS: usize = 15;
const MAX_PASSWORD_CHARS: usize = 128;

pub fn read_password_hash() -> Result<String> {
    let stdin = io::stdin();
    let password = if stdin.is_terminal() {
        Password::new("Owner password:")
            .with_custom_confirmation_message("Confirm owner password:")
            .prompt()
            .context("Could not read owner password")?
    } else {
        stdin
            .lines()
            .next()
            .transpose()
            .context("Could not read owner password")?
            .context("Provide the owner password on standard input")?
    };

    ensure!(
        (MIN_PASSWORD_CHARS..=MAX_PASSWORD_CHARS).contains(&password.chars().count()),
        "Owner password must have {MIN_PASSWORD_CHARS} to {MAX_PASSWORD_CHARS} characters"
    );
    password::hash(&password)
}
