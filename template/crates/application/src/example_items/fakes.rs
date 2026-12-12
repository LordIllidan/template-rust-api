use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use domain::example_items::{ExampleItem, ExampleItemEvent};
use uuid::Uuid;

use super::ExampleItemRepository;
use crate::AppError;

/// In-memory port implementation for handler tests.
#[derive(Default)]
pub struct InMemoryExampleItemRepository {
    items: Mutex<Vec<ExampleItem>>,
    published: Mutex<Vec<ExampleItemEvent>>,
    saves: AtomicUsize,
}

impl InMemoryExampleItemRepository {
    pub fn save_count(&self) -> usize {
        self.saves.load(Ordering::SeqCst)
    }

    pub fn outbox(&self) -> Vec<ExampleItemEvent> {
        with(&self.published, |events| events.clone())
    }
}

#[async_trait]
impl ExampleItemRepository for InMemoryExampleItemRepository {
    async fn find(&self, id: Uuid) -> Result<Option<ExampleItem>, AppError> {
        Ok(with(&self.items, |items| {
            items.iter().find(|item| item.id() == id).cloned()
        }))
    }

    async fn list(&self) -> Result<Vec<ExampleItem>, AppError> {
        Ok(with(&self.items, |items| items.clone()))
    }

    async fn save(&self, item: &mut ExampleItem) -> Result<(), AppError> {
        with(&self.published, |events| {
            events.extend_from_slice(item.pending_events());
        });
        item.clear_events();
        let saved = item.clone();
        with(&self.items, |items| {
            items.retain(|existing| existing.id() != saved.id());
            items.push(saved);
        });
        self.saves.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

fn with<T, R>(lock: &Mutex<T>, action: impl FnOnce(&mut T) -> R) -> R {
    action(&mut lock.lock().unwrap())
}
