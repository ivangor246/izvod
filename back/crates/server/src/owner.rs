use std::io::{self, IsTerminal};

use anyhow::{Context, Result, ensure};
use inquire::Password;
use izvod_application::owner_sessions::password;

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
        password::has_valid_length(&password),
        "Owner password must have {} to {} characters",
        password::PASSWORD_LENGTH.start(),
        password::PASSWORD_LENGTH.end()
    );
    password::hash(&password)
}
