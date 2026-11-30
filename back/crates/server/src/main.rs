mod http;
mod owner;
mod shutdown;
mod workers;

use std::env;
use std::net::SocketAddr;
use std::num::NonZeroU32;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use izvod_adapters::brave_search::BraveSearch;
use izvod_adapters::documents::DocumentClient;
use izvod_adapters::model_client::ModelClient;
use izvod_adapters::postgres::{CredentialStore, Postgres};
use izvod_adapters::telegram::Telegram;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;

enum Command {
    Serve(SocketAddr),
    Migrate,
    SetOwnerPassword { password_hash: String },
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::builder()
                .with_default_directive(LevelFilter::INFO.into())
                .from_env_lossy(),
        )
        .init();

    if let Err(error) = run().await {
        tracing::error!(error = %format_args!("{error:#}"), "Izvod failed");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

async fn run() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let command = match (args.next().as_deref(), args.next()) {
        (None, None) => Command::Serve(bind_address()?),
        (Some(command), None) if command == "migrate" => Command::Migrate,
        (Some(command), None) if command == "set-owner-password" => Command::SetOwnerPassword {
            password_hash: owner::read_password_hash()?,
        },
        _ => bail!("Usage: izvod-server [migrate | set-owner-password]"),
    };

    let mut shutdown = Box::pin(shutdown::signal().context("Could not install shutdown handlers")?);
    let database = tokio::select! {
        biased;
        () = &mut shutdown => return Ok(()),
        database = initialize_database() => database?,
    };

    match command {
        Command::Serve(address) => {
            let listener = TcpListener::bind(address)
                .await
                .with_context(|| format!("Could not bind HTTP listener to {address}"))?;
            tracing::info!(address = %listener.local_addr()?, "HTTP server listening");
            let documents = DocumentClient::new()?;
            let credentials = CredentialStore::from_env(database.clone())?.map(Arc::new);
            let search = BraveSearch::new(credentials.clone())?;
            let scheduled_search = credentials.as_ref().map(|_| search.clone());
            let ollama_url = match env::var("IZVOD_OLLAMA_URL") {
                Ok(url) => url,
                Err(env::VarError::NotPresent) => "http://localhost:11434".to_owned(),
                Err(error) => return Err(error).context("Invalid IZVOD_OLLAMA_URL"),
            };
            let models = ModelClient::new(&ollama_url, credentials.clone(), model_timeout()?)?;
            let telegram = Telegram::new(credentials.clone())?;
            let scheduled_bot = credentials.as_ref().map(|_| telegram.clone());
            let app = http::router(
                database.clone(),
                documents.clone(),
                credentials,
                search,
                models.clone(),
                telegram,
            );
            axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    tokio::select! {
                        biased;
                        () = shutdown => {},
                        () = workers::run(database, documents, scheduled_search, models, scheduled_bot) => {},
                    }
                })
                .await
                .context("HTTP server failed")?;
        }
        Command::Migrate => {}
        Command::SetOwnerPassword { password_hash } => {
            database.set_owner_password(&password_hash).await?;
            tracing::info!("Owner password saved");
        }
    }

    Ok(())
}

async fn initialize_database() -> Result<Postgres> {
    let database = Postgres::connect().await?;
    database.migrate().await?;
    tracing::info!("Database migrations applied");
    Ok(database)
}

fn model_timeout() -> Result<Duration> {
    let value = match env::var("IZVOD_MODEL_TIMEOUT_SECONDS") {
        Ok(value) => value,
        Err(env::VarError::NotPresent) => String::new(),
        Err(error) => return Err(error).context("Invalid IZVOD_MODEL_TIMEOUT_SECONDS"),
    };
    let seconds = if value.is_empty() {
        300
    } else {
        value
            .parse::<NonZeroU32>()
            .context("IZVOD_MODEL_TIMEOUT_SECONDS must be a positive whole number of seconds")?
            .get()
    };
    Ok(Duration::from_secs(u64::from(seconds)))
}

fn bind_address() -> Result<SocketAddr> {
    let address = env::var("IZVOD_BIND_ADDR").context("Set IZVOD_BIND_ADDR to the HTTP listen address")?;
    address
        .parse()
        .context("IZVOD_BIND_ADDR must be an IP address and port")
}
