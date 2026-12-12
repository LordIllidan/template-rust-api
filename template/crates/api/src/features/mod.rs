//! Feature slices. Each feature exposes `router()`; features never import each other.

pub mod example_items;

use utoipa_axum::router::OpenApiRouter;

use crate::hosting::AppState;

/// All business endpoints. They require an authenticated caller (`hosting::app`) and a scope.
#[must_use]
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().merge(example_items::router())
}
