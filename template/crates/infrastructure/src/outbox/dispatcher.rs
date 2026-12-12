use tokio::task::JoinHandle;
use tokio::time::{MissedTickBehavior, interval};

use super::OutboxProcessor;

/// Background loop: runs [`OutboxProcessor::process_batch`] every `poll_interval`.
/// Returns `None` when the dispatcher is disabled (`OUTBOX_ENABLED=false`, tests).
#[must_use]
pub fn spawn_dispatcher(processor: OutboxProcessor) -> Option<JoinHandle<()>> {
    if !processor.options().enabled {
        return None;
    }

    Some(tokio::spawn(async move {
        let mut ticks = interval(processor.options().poll_interval);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            ticks.tick().await;
            if let Err(error) = processor.process_batch().await {
                // E.g. database unavailable: keep the loop alive and retry on the next tick.
                tracing::error!(error = %error, "outbox batch failed; retrying on the next tick");
            }
        }
    }))
}
