//! Integration tests: the real router (all middleware, real adapters) against a throwaway
//! PostgreSQL with migrations applied. One test binary (fast linking, shared support code).
//! Modules are `#[cfg(test)]` so clippy treats helpers as test code (unwrap/expect allowed).

#[cfg(test)]
mod example_items_endpoints;
#[cfg(test)]
mod health;
#[cfg(test)]
mod openapi_contract;
#[cfg(test)]
mod outbox;
#[cfg(test)]
mod support;
