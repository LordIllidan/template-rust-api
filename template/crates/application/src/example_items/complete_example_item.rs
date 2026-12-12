//! Use case: mark an item as done.

use std::sync::Arc;

use domain::example_items::{ExampleItem, errors};
use uuid::Uuid;

use super::ExampleItemRepository;
use crate::AppError;
use crate::abstractions::Clock;

pub struct Command {
    pub id: Uuid,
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
        let mut item = self
            .items
            .find(command.id)
            .await?
            .ok_or_else(|| errors::not_found(command.id))?;
        item.complete(self.clock.now())?;
        self.items.save(&mut item).await?;
        Ok(item)
    }
}

#[cfg(test)]
mod tests {
    use domain::common::{ErrorKind, new_id, normalize};
    use domain::example_items::{ExampleItemEvent, ExampleItemStatus};
    use time::Duration;

    use super::*;
    use crate::example_items::fakes::InMemoryExampleItemRepository;
    use crate::testing::FakeClock;

    async fn seed(items: &InMemoryExampleItemRepository, clock: &FakeClock) -> ExampleItem {
        let mut item = ExampleItem::create("Pierwszy", clock.now()).unwrap();
        items.save(&mut item).await.unwrap();
        item
    }

    #[tokio::test]
    async fn marks_item_done() {
        let items = Arc::new(InMemoryExampleItemRepository::default());
        let clock = Arc::new(FakeClock::new());
        let item = seed(&items, &clock).await;
        clock.advance(Duration::hours(1));

        let completed = Handler::new(items.clone(), clock.clone())
            .handle(Command { id: item.id() })
            .await
            .unwrap();

        assert_eq!(completed.status(), ExampleItemStatus::Done);
        assert_eq!(completed.completed_at(), Some(normalize(clock.now())));
        assert_eq!(items.save_count(), 2);
        assert!(matches!(
            items.outbox().last(),
            Some(ExampleItemEvent::Completed(_))
        ));
    }

    #[tokio::test]
    async fn unknown_id_is_not_found() {
        let items = Arc::new(InMemoryExampleItemRepository::default());
        let clock = Arc::new(FakeClock::new());

        let error = Handler::new(items, clock.clone())
            .handle(Command {
                id: new_id(clock.now()),
            })
            .await
            .unwrap_err();

        assert!(matches!(error, AppError::Domain(e) if e.kind == ErrorKind::NotFound));
    }

    #[tokio::test]
    async fn already_done_is_a_conflict_and_saves_nothing() {
        let items = Arc::new(InMemoryExampleItemRepository::default());
        let clock = Arc::new(FakeClock::new());
        let item = seed(&items, &clock).await;
        let handler = Handler::new(items.clone(), clock);
        handler.handle(Command { id: item.id() }).await.unwrap();

        let error = handler.handle(Command { id: item.id() }).await.unwrap_err();

        assert!(matches!(error, AppError::Domain(e) if e == errors::already_done()));
        assert_eq!(items.save_count(), 2);
    }
}
