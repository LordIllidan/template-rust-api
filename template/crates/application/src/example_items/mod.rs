//! `ExampleItems` feature: one module per use case (`Command`/`Query` + `Handler`) and its ports.
//! Features never import each other (tests/architecture); share through `domain` or `abstractions`.

pub mod complete_example_item;
pub mod create_example_item;
#[cfg(test)]
mod fakes;
pub mod get_example_item;
pub mod list_example_items;
mod ports;

pub use ports::ExampleItemRepository;
