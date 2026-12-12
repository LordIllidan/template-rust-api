use async_trait::async_trait;
use domain::example_items::ExampleItem;
use uuid::Uuid;

use crate::AppError;

/// Port: persistence of [`ExampleItem`]. Implemented in infrastructure (exactly one adapter).
#[async_trait]
pub trait ExampleItemRepository: Send + Sync {
    async fn find(&self, id: Uuid) -> Result<Option<ExampleItem>, AppError>;

    async fn list(&self) -> Result<Vec<ExampleItem>, AppError>;

    /// Inserts or updates the item and moves its pending domain events to the outbox, in ONE
    /// transaction (transactional outbox), then clears the events on the item.
    async fn save(&self, item: &mut ExampleItem) -> Result<(), AppError>;
}
