//! Use case: list all items, newest first.

use std::cmp::Reverse;
use std::sync::Arc;

use domain::example_items::ExampleItem;

use super::ExampleItemRepository;
use crate::AppError;

pub struct Query;

pub struct Handler {
    items: Arc<dyn ExampleItemRepository>,
}

impl Handler {
    #[must_use]
    pub fn new(items: Arc<dyn ExampleItemRepository>) -> Self {
        Self { items }
    }

    pub async fn handle(&self, _query: Query) -> Result<Vec<ExampleItem>, AppError> {
        let mut items = self.items.list().await?;
        items.sort_by_key(|item| Reverse((item.created_at(), item.id())));
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::abstractions::Clock;
    use crate::example_items::fakes::InMemoryExampleItemRepository;
    use crate::testing::FakeClock;

    #[tokio::test]
    async fn lists_newest_first() {
        let items = Arc::new(InMemoryExampleItemRepository::default());
        let clock = FakeClock::new();
        let mut older = ExampleItem::create("Starszy", clock.now()).unwrap();
        clock.advance(Duration::minutes(1));
        let mut newer = ExampleItem::create("Nowszy", clock.now()).unwrap();
        items.save(&mut older).await.unwrap();
        items.save(&mut newer).await.unwrap();

        let listed = Handler::new(items).handle(Query).await.unwrap();

        let names: Vec<&str> = listed.iter().map(ExampleItem::name).collect();
        assert_eq!(names, ["Nowszy", "Starszy"]);
    }

    #[tokio::test]
    async fn empty_repository_gives_empty_list() {
        let items = Arc::new(InMemoryExampleItemRepository::default());

        let listed = Handler::new(items).handle(Query).await.unwrap();

        assert_eq!(listed, [] as [domain::example_items::ExampleItem; 0]);
    }
}
