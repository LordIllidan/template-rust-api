//! HTTP adapter of the `ExampleItems` feature.

mod contracts;
mod endpoints;
mod scopes;

pub use contracts::{CreateExampleItemRequest, ExampleItemResponse, ExampleItemStatus};
pub use endpoints::router;
pub use scopes::{ExampleItemsRead, ExampleItemsWrite};
