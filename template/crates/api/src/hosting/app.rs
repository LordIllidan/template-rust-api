use std::sync::Arc;

use application::abstractions::Clock;
use application::example_items::ExampleItemRepository;
use axum::Router;
use axum::http::Request;
use axum::middleware::from_fn_with_state;
use axum::routing::get;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::trace::TraceLayer;

use super::auth::{Authenticator, authenticate};
use super::health::{self, ReadinessCheck};
use super::{openapi, problem, telemetry};

/// Dependencies of the endpoints (the composition root in `cli` fills it with production adapters,
/// the integration tests with a test authenticator).
#[derive(Clone)]
pub struct AppState {
    pub example_items: Arc<dyn ExampleItemRepository>,
    pub clock: Arc<dyn Clock>,
    pub authenticator: Arc<dyn Authenticator>,
    pub readiness: Arc<dyn ReadinessCheck>,
}

/// The whole HTTP pipeline. Business endpoints (features) require an authenticated caller by
/// default; only health checks and the `OpenAPI` document are anonymous (declared here, in hosting).
pub fn router(state: AppState) -> Router {
    let (business, _) = openapi::api_router().split_for_parts();
    let business = business.route_layer(from_fn_with_state(
        state.authenticator.clone(),
        authenticate,
    ));
    let document = openapi::document();

    Router::new()
        .merge(business)
        // Liveness: the process answers. Readiness: dependencies (database) answer.
        .route("/healthz/live", get(health::live))
        .route("/healthz/ready", get(health::ready))
        .route(
            "/openapi/v1.json",
            get(move || std::future::ready(axum::Json(document.clone()))),
        )
        .with_state(state.clone())
        // Outermost first: trace span -> problem details (incl. framework rejections) -> panics.
        .layer(CatchPanicLayer::new())
        .layer(from_fn_with_state(state.clock, problem::problem_details))
        .layer(TraceLayer::new_for_http().make_span_with(|request: &Request<_>| {
            telemetry::request_span(request)
        }))
}
