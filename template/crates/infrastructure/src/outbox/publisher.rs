use std::error::Error;

use async_trait::async_trait;

use super::OutboxMessage;

pub type PublishError = Box<dyn Error + Send + Sync>;

/// Sends one outbox message to the message broker. The template ships [`LoggingOutboxPublisher`];
/// replace it with a broker adapter (e.g. Kafka, `RabbitMQ`, NATS) when the system's broker is chosen.
/// An error marks the message as failed; it is retried on the next poll until `max_attempts`.
#[async_trait]
pub trait OutboxPublisher: Send + Sync {
    async fn publish(&self, message: &OutboxMessage) -> Result<(), PublishError>;
}

/// Default publisher until a broker exists: writes the event to the log (visible in OpenTelemetry).
pub struct LoggingOutboxPublisher;

#[async_trait]
impl OutboxPublisher for LoggingOutboxPublisher {
    async fn publish(&self, message: &OutboxMessage) -> Result<(), PublishError> {
        tracing::info!(
            event_type = %message.event_type,
            message_id = %message.id,
            "published outbox message"
        );
        Ok(())
    }
}
