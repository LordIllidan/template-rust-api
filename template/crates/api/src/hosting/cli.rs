//! Sub-commands and the production composition root.

use std::net::Ipv4Addr;
use std::sync::Arc;

use infrastructure::Database;
use infrastructure::outbox::{LoggingOutboxPublisher, OutboxProcessor, spawn_dispatcher};
use tokio::net::TcpListener;

use super::jwt::JwtAuthenticator;
use super::settings::Settings;
use super::{AppState, BoxError, openapi, router, telemetry};

/// `serve` (default) | `migrate` | `openapi <path>`.
pub async fn run(args: &[String]) -> Result<(), BoxError> {
    match args.first().map(String::as_str) {
        None | Some("serve") => serve(Settings::from_env()?).await,
        Some("migrate") => migrate(Settings::from_env()?).await,
        Some("openapi") => {
            let path = args.get(1).ok_or("usage: openapi <path>")?;
            tokio::fs::write(path, openapi::document_json()).await?;
            Ok(())
        }
        Some(other) => {
            Err(format!("unknown command '{other}': use serve | migrate | openapi <path>").into())
        }
    }
}

async fn serve(settings: Settings) -> Result<(), BoxError> {
    let _telemetry = telemetry::init(settings.otlp_endpoint.as_deref())?;
    let database = Database::connect_lazy(&settings.database_url)?;
    let adapters = infrastructure::adapters(&database);
    let state = AppState {
        example_items: adapters.example_items,
        clock: adapters.clock.clone(),
        authenticator: Arc::new(JwtAuthenticator::new(&settings.jwt)?),
        readiness: Arc::new(database.clone()),
    };
    let dispatcher = spawn_dispatcher(OutboxProcessor::new(
        database,
        Arc::new(LoggingOutboxPublisher),
        adapters.clock,
        settings.outbox,
    ));

    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, settings.port)).await?;
    tracing::info!(port = settings.port, "listening");
    axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    if let Some(dispatcher) = dispatcher {
        dispatcher.abort();
    }
    Ok(())
}

/// Applies pending migrations and exits. A deployment step (or `just db-migrate`), never implicit.
async fn migrate(settings: Settings) -> Result<(), BoxError> {
    let _telemetry = telemetry::init(settings.otlp_endpoint.as_deref())?;
    Database::connect(&settings.database_url)
        .await?
        .migrate()
        .await?;
    tracing::info!("migrations applied");
    Ok(())
}

async fn shutdown_signal() {
    let interrupt = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %error, "cannot listen for Ctrl+C");
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(error = %error, "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
    tracing::info!("shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn unknown_command_fails_with_usage() {
        let error = run(&["frobnicate".to_owned()]).await.unwrap_err();

        assert!(error.to_string().contains("serve | migrate"));
    }

    #[tokio::test]
    async fn openapi_requires_a_path() {
        assert!(run(&["openapi".to_owned()]).await.is_err());
    }
}
