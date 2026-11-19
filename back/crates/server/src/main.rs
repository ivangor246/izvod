mod http;
mod shutdown;

use std::env;
use std::net::SocketAddr;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use izvod_adapters::postgres::Postgres;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;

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
    let address = match (args.next().as_deref(), args.next()) {
        (None, None) => Some(bind_address()?),
        (Some(command), None) if command == "migrate" => None,
        _ => bail!("Usage: izvod-server [migrate]"),
    };

    let mut shutdown = Box::pin(shutdown::signal().context("Could not install shutdown handlers")?);
    let database = tokio::select! {
        biased;
        () = &mut shutdown => return Ok(()),
        database = initialize_database() => database?,
    };

    if let Some(address) = address {
        let listener = TcpListener::bind(address)
            .await
            .with_context(|| format!("Could not bind HTTP listener to {address}"))?;
        tracing::info!(address = %listener.local_addr()?, "HTTP server listening");
        axum::serve(listener, http::router(database))
            .with_graceful_shutdown(shutdown)
            .await
            .context("HTTP server failed")?;
    }

    Ok(())
}

async fn initialize_database() -> Result<Postgres> {
    let database = Postgres::connect().await?;
    database.migrate().await?;
    tracing::info!("Database migrations applied");
    Ok(database)
}

fn bind_address() -> Result<SocketAddr> {
    let address = env::var("IZVOD_BIND_ADDR").context("Set IZVOD_BIND_ADDR to the HTTP listen address")?;
    address
        .parse()
        .context("IZVOD_BIND_ADDR must be an IP address and port")
}
