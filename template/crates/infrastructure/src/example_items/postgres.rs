use application::AppError;
use application::example_items::ExampleItemRepository;
use async_trait::async_trait;
use domain::example_items::{ExampleItem, ExampleItemStatus};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::database::Database;
use crate::outbox;

/// sqlx adapter of [`ExampleItemRepository`]. Queries are compile-time checked (`.sqlx/`).
pub(crate) struct PgExampleItemRepository {
    database: Database,
}

impl PgExampleItemRepository {
    pub(crate) fn new(database: Database) -> Self {
        Self { database }
    }
}

struct Row {
    id: Uuid,
    name: String,
    status: String,
    created_at: OffsetDateTime,
    completed_at: Option<OffsetDateTime>,
}

impl TryFrom<Row> for ExampleItem {
    type Error = AppError;

    fn try_from(row: Row) -> Result<Self, Self::Error> {
        let status = ExampleItemStatus::parse(&row.status).ok_or_else(|| {
            AppError::unexpected(format!("unknown example item status '{}'", row.status))
        })?;
        Ok(ExampleItem::restore(
            row.id,
            row.name,
            status,
            row.created_at,
            row.completed_at,
        ))
    }
}

#[async_trait]
impl ExampleItemRepository for PgExampleItemRepository {
    async fn find(&self, id: Uuid) -> Result<Option<ExampleItem>, AppError> {
        sqlx::query_as!(
            Row,
            "SELECT id, name, status, created_at, completed_at FROM example_items WHERE id = $1",
            id
        )
        .fetch_optional(self.database.pool())
        .await
        .map_err(AppError::unexpected)?
        .map(ExampleItem::try_from)
        .transpose()
    }

    async fn list(&self) -> Result<Vec<ExampleItem>, AppError> {
        sqlx::query_as!(
            Row,
            "SELECT id, name, status, created_at, completed_at FROM example_items \
             ORDER BY created_at DESC"
        )
        .fetch_all(self.database.pool())
        .await
        .map_err(AppError::unexpected)?
        .into_iter()
        .map(ExampleItem::try_from)
        .collect()
    }

    async fn save(&self, item: &mut ExampleItem) -> Result<(), AppError> {
        let mut tx = self
            .database
            .pool()
            .begin()
            .await
            .map_err(AppError::unexpected)?;
        sqlx::query!(
            "INSERT INTO example_items (id, name, status, created_at, completed_at) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (id) DO UPDATE \
             SET name = EXCLUDED.name, status = EXCLUDED.status, completed_at = EXCLUDED.completed_at",
            item.id(),
            item.name(),
            item.status().as_str(),
            item.created_at(),
            item.completed_at(),
        )
        .execute(&mut *tx)
        .await
        .map_err(AppError::unexpected)?;
        outbox::enqueue(&mut tx, item.pending_events()).await?;
        tx.commit().await.map_err(AppError::unexpected)?;
        item.clear_events();
        Ok(())
    }
}
