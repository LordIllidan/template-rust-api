//! Example aggregate. A placeholder: replace it with the first real feature, then delete it.

pub mod errors;
mod events;
mod example_item;

pub use events::{ExampleItemCompleted, ExampleItemCreated, ExampleItemEvent};
pub use example_item::{ExampleItem, ExampleItemStatus, NAME_MAX_LENGTH};
