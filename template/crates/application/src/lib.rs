//! Application layer: use cases orchestrate the domain and talk to the outside through ports
//! (traits) implemented in `infrastructure`. Depends only on `domain` (tests/architecture).

pub mod abstractions;
mod error;
pub mod example_items;
#[cfg(test)]
mod testing;

pub use error::AppError;
