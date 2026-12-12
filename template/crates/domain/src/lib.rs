//! Domain layer: business rules in entities, expected failures as [`common::DomainError`],
//! domain events for other services. No I/O, no web or database crates (tests/architecture).

pub mod common;
pub mod example_items;
