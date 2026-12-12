//! Cross-cutting HTTP setup shared by all endpoints.

mod app;
pub mod auth;
pub mod cli;
pub mod health;
pub mod jwt;
pub mod openapi;
pub mod problem;
mod service;
pub mod settings;
pub mod telemetry;
pub mod validation;

pub use app::{AppState, router};
pub use service::SERVICE_NAME;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;
