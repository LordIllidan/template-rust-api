//! Api layer: HTTP adapter of the use cases. `features/<feature>/` holds endpoints and contracts,
//! `hosting/` the cross-cutting setup (auth, problem details, validation, `OpenAPI`, telemetry).

pub mod features;
pub mod hosting;
