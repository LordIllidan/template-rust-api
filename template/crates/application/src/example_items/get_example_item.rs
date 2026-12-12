//! Use case: read one item.

use std::sync::Arc;

use domain::example_items::{ExampleItem, errors};
use uuid::Uuid;

use super::ExampleItemRepository;
use crate::AppError;

pub struct Query {
    pub id: Uuid,
}

pub struct Handler {
    items: Arc<dyn ExampleItemRepository>,
}

impl Handler {
    #[must_use]
    pub fn new(items: Arc<dyn ExampleItemRepository>) -> Self {
        Self { items }
    }

    pub async fn handle(&self, query: Query) -> Result<ExampleItem, AppError> {
        self.items
            .find(query.id)
            .await?
            .ok_or_else(|| errors::not_found(query.id).into())
    }
}

#[cfg(test)]
mod tests {
    use domain::common::{ErrorKind, new_id};

    use super::*;
    use crate::abstractions::Clock;
    use crate::example_items::fakes::InMemoryExampleItemRepository;
    use crate::testing::FakeClock;

    #[tokio::test]
    async fn returns_saved_item() {
        let items = Arc::new(InMemoryExampleItemRepository::default());
        let mut item = ExampleItem::create("Pierwszy", FakeClock::new().now()).unwrap();
        items.save(&mut item).await.unwrap();

        let found = Handler::new(items)
            .handle(Query { id: item.id() })
            .await
            .unwrap();

        assert_eq!(found, item);
    }

    #[tokio::test]
    async fn unknown_id_is_not_found() {
        let items = Arc::new(InMemoryExampleItemRepository::default());

        let error = Handler::new(items)
            .handle(Query {
                id: new_id(FakeClock::new().now()),
            })
            .await
            .unwrap_err();

        assert!(matches!(error, AppError::Domain(e) if e.kind == ErrorKind::NotFound));
    }
}
