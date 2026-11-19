use std::env;

use anyhow::{Context, Result, bail};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

#[derive(Clone)]
pub struct Postgres {
    pool: PgPool,
}

impl Postgres {
    pub async fn connect() -> Result<Self> {
        let pool = PgPoolOptions::new()
            .connect_with(connect_options()?)
            .await
            .context("Could not connect to PostgreSQL")?;
        Ok(Self { pool })
    }

    pub async fn migrate(&self) -> Result<()> {
        // PostgreSQL prefers a schema named after the login once that schema exists.
        sqlx::migrate!()
            .dangerous_set_table_name("public._sqlx_migrations")
            .run(&self.pool)
            .await
            .context("Could not apply PostgreSQL migrations")
    }

    pub async fn check(&self) -> Result<()> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .context("PostgreSQL readiness check failed")?;
        Ok(())
    }
}

fn connect_options() -> Result<PgConnectOptions> {
    // SQLx looks up the password file after resolving connection URL parameters.
    let mut params = form_urlencoded::Serializer::new(String::from("postgres://?"));
    params.append_pair("application_name", "izvod");
    for (variable, parameter) in [
        ("PG_HOST", "host"),
        ("PG_DB", "dbname"),
        ("PG_USER", "user"),
        ("PG_PASS", "password"),
    ] {
        if let Some(value) = optional_env(variable)? {
            params.append_pair(parameter, &value);
        }
    }

    params
        .finish()
        .parse()
        .context("Could not configure PostgreSQL connection")
}

fn optional_env(name: &str) -> Result<Option<String>> {
    match env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => bail!("{name} must contain valid UTF-8"),
    }
}
