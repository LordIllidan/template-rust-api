//! Use case: create a new item.

use std::sync::Arc;

use domain::example_items::ExampleItem;

use super::ExampleItemRepository;
use crate::AppError;
use crate::abstractions::Clock;

pub struct Command {
    pub name: String,
}

pub struct Handler {
    items: Arc<dyn ExampleItemRepository>,
    clock: Arc<dyn Clock>,
}

impl Handler {
    #[must_use]
    pub fn new(items: Arc<dyn ExampleItemRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { items, clock }
    }

    pub async fn handle(&self, command: Command) -> Result<ExampleItem, AppError> {
        let mut item = ExampleItem::create(&command.name, self.clock.now())?;
        self.items.save(&mut item).await?;
        Ok(item)
    }
}

#[cfg(test)]
mod tests {
    use domain::common::normalize;
    use domain::example_items::{ExampleItemEvent, ExampleItemStatus, errors};

    use super::*;
    use crate::example_items::fakes::InMemoryExampleItemRepository;
    use crate::testing::FakeClock;

    fn handler(items: &Arc<InMemoryExampleItemRepository>, clock: &Arc<FakeClock>) -> Handler {
        Handler::new(items.clone(), clock.clone())
    }

    #[tokio::test]
    async fn creates_and_saves_item_with_created_event() {
        let items = Arc::new(InMemoryExampleItemRepository::default());
        let clock = Arc::new(FakeClock::new());

        let item = handler(&items, &clock)
            .handle(Command {
                name: "Pierwszy".to_owned(),
            })
            .await
            .unwrap();

        assert_eq!(item.status(), ExampleItemStatus::New);
        assert_eq!(item.created_at(), normalize(clock.now()));
        assert_eq!(items.save_count(), 1);
        assert!(matches!(
            items.outbox().as_slice(),
            [ExampleItemEvent::Created(_)]
        ));
        assert_eq!(items.find(item.id()).await.unwrap(), Some(item));
    }

    #[tokio::test]
    async fn invalid_name_saves_nothing() {
        let items = Arc::new(InMemoryExampleItemRepository::default());
        let clock = Arc::new(FakeClock::new());

        let error = handler(&items, &clock)
            .handle(Command {
                name: "  ".to_owned(),
            })
            .await
            .unwrap_err();

        assert!(matches!(error, AppError::Domain(e) if e.code == errors::NAME_REQUIRED));
        assert_eq!(items.save_count(), 0);
    }
}
