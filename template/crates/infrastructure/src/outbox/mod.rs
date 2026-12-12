//! Transactional outbox: domain events are written to `outbox_messages` in the SAME transaction as
//! the state change ([`enqueue`]), then published by [`OutboxProcessor`] (background loop:
//! [`spawn_dispatcher`]). Delivery is at-least-once: consumers deduplicate by message id.

mod dispatcher;
mod processor;
mod publisher;

use application::AppError;
use domain::common::{DomainEvent, new_id};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

pub use dispatcher::spawn_dispatcher;
pub use processor::{OutboxOptions, OutboxProcessor};
pub use publisher::{LoggingOutboxPublisher, OutboxPublisher, PublishError};

/// A domain event waiting to be published.
#[derive(Debug, Clone, PartialEq)]
pub struct OutboxMessage {
    /// Message id: consumers use it to deduplicate.
    pub id: Uuid,
    /// Event type name, e.g. `ExampleItemCreated`. Part of the integration contract.
    pub event_type: String,
    pub payload: serde_json::Value,
    pub occurred_at: OffsetDateTime,
    pub attempts: i32,
}

/// Stores events in the outbox inside the caller's transaction.
pub(crate) async fn enqueue<E: DomainEvent>(
    connection: &mut PgConnection,
    events: &[E],
) -> Result<(), AppError> {
    for event in events {
        let payload = serde_json::to_value(event).map_err(AppError::unexpected)?;
        sqlx::query!(
            "INSERT INTO outbox_messages (id, type, payload, occurred_at) VALUES ($1, $2, $3, $4)",
            new_id(event.occurred_at()),
            event.event_type(),
            payload,
            event.occurred_at(),
        )
        .execute(&mut *connection)
        .await
        .map_err(AppError::unexpected)?;
    }
    Ok(())
}
