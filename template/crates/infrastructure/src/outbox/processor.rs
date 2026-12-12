use std::sync::Arc;
use std::time::Duration;

use application::abstractions::Clock;
use domain::common::normalize;

use super::{OutboxMessage, OutboxPublisher};
use crate::Database;

const LAST_ERROR_MAX_CHARS: usize = 2000;

/// Outbox settings (environment variables `OUTBOX_*`, see `api::hosting::settings`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxOptions {
    /// Runs the background dispatcher. Tests switch it off and call [`OutboxProcessor`] directly.
    pub enabled: bool,
    pub poll_interval: Duration,
    pub batch_size: i64,
    /// After this many failed attempts a message stays in the table for a human to inspect.
    pub max_attempts: i32,
}

impl Default for OutboxOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            poll_interval: Duration::from_secs(2),
            batch_size: 50,
            max_attempts: 10,
        }
    }
}

/// Publishes one batch of pending outbox messages. Rows are locked with `FOR UPDATE SKIP LOCKED`,
/// so several instances of the service can run the dispatcher without sending a message twice
/// concurrently.
#[derive(Clone)]
pub struct OutboxProcessor {
    database: Database,
    publisher: Arc<dyn OutboxPublisher>,
    clock: Arc<dyn Clock>,
    options: OutboxOptions,
}

impl OutboxProcessor {
    #[must_use]
    pub fn new(
        database: Database,
        publisher: Arc<dyn OutboxPublisher>,
        clock: Arc<dyn Clock>,
        options: OutboxOptions,
    ) -> Self {
        Self {
            database,
            publisher,
            clock,
            options,
        }
    }

    #[must_use]
    pub fn options(&self) -> &OutboxOptions {
        &self.options
    }

    /// Returns the number of messages handled (published or failed).
    pub async fn process_batch(&self) -> Result<usize, sqlx::Error> {
        let mut tx = self.database.pool().begin().await?;
        let messages = sqlx::query_as!(
            OutboxMessage,
            "SELECT id, type AS event_type, payload, occurred_at, attempts FROM outbox_messages \
             WHERE processed_at IS NULL AND attempts < $1 \
             ORDER BY occurred_at \
             LIMIT $2 \
             FOR UPDATE SKIP LOCKED",
            self.options.max_attempts,
            self.options.batch_size,
        )
        .fetch_all(&mut *tx)
        .await?;

        for message in &messages {
            match self.publisher.publish(message).await {
                Ok(()) => {
                    sqlx::query!(
                        "UPDATE outbox_messages SET processed_at = $2 WHERE id = $1",
                        message.id,
                        normalize(self.clock.now()),
                    )
                    .execute(&mut *tx)
                    .await?;
                }
                Err(error) => {
                    // A broken message must not block the others; it is retried until max_attempts.
                    tracing::warn!(
                        event_type = %message.event_type,
                        message_id = %message.id,
                        error = %error,
                        "publishing outbox message failed"
                    );
                    let last_error: String = error
                        .to_string()
                        .chars()
                        .take(LAST_ERROR_MAX_CHARS)
                        .collect();
                    sqlx::query!(
                        "UPDATE outbox_messages SET attempts = attempts + 1, last_error = $2 \
                         WHERE id = $1",
                        message.id,
                        last_error,
                    )
                    .execute(&mut *tx)
                    .await?;
                }
            }
        }

        tx.commit().await?;
        Ok(messages.len())
    }
}
