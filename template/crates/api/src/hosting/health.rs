//! Health endpoints (anonymous, not in the `OpenAPI` document): orchestrator probes.

use async_trait::async_trait;
use axum::extract::State;
use axum::http::StatusCode;
use infrastructure::Database;

use super::AppState;

/// Dependencies that must answer before the instance receives traffic.
#[async_trait]
pub trait ReadinessCheck: Send + Sync {
    async fn is_ready(&self) -> bool;
}

#[async_trait]
impl ReadinessCheck for Database {
    async fn is_ready(&self) -> bool {
        self.ping().await
    }
}

/// Liveness: the process answers (no dependency checks, or a database outage restarts every pod).
pub async fn live() -> &'static str {
    "Healthy"
}

/// Readiness: the database answers.
pub async fn ready(State(state): State<AppState>) -> (StatusCode, &'static str) {
    if state.readiness.is_ready().await {
        (StatusCode::OK, "Healthy")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "Unhealthy")
    }
}
