//! Infrastructure layer: adapters for the application ports. Adapters are private to this crate
//! (tests/architecture) and reachable only through [`adapters`] as `Arc<dyn Port>`.

mod clock;
mod database;
mod example_items;
pub mod outbox;

use std::sync::Arc;

use application::abstractions::Clock;
use application::example_items::ExampleItemRepository;

pub use database::Database;

/// Port implementations wired to one database. The api composition root passes them to handlers.
#[derive(Clone)]
pub struct Adapters {
    pub clock: Arc<dyn Clock>,
    pub example_items: Arc<dyn ExampleItemRepository>,
}

#[must_use]
pub fn adapters(database: &Database) -> Adapters {
    Adapters {
        clock: Arc::new(clock::SystemClock),
        example_items: Arc::new(example_items::PgExampleItemRepository::new(
            database.clone(),
        )),
    }
}
