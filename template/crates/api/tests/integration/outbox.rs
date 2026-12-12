//! Domain events reach the outbox in the same transaction and are published by the processor.

use std::sync::Arc;
use std::time::Duration;

use api::features::example_items::{ExampleItemResponse, ExampleItemsWrite};
use api::hosting::auth::Scope;
use application::abstractions::Clock;
use async_trait::async_trait;
use axum::http::StatusCode;
use infrastructure::outbox::{
    LoggingOutboxPublisher, OutboxMessage, OutboxOptions, OutboxProcessor, OutboxPublisher,
    PublishError, spawn_dispatcher,
};

use time::OffsetDateTime;

use crate::support::{TestApp, auth};

#[tokio::test]
async fn creating_an_item_stores_event_in_outbox_then_processor_publishes_it() {
    let app = TestApp::start().await;
    let response = app
        .post(
            "/api/example-items",
            Some(r#"{"name":"Z outboxa"}"#),
            Some(&auth(&[ExampleItemsWrite::NAME])),
        )
        .await;
    assert_eq!(response.status, StatusCode::CREATED);
    let item: ExampleItemResponse = response.json();

    let stored = sqlx::query!(
        "SELECT type AS event_type, payload, processed_at FROM outbox_messages \
         WHERE payload->>'itemId' = $1",
        item.id.to_string()
    )
    .fetch_one(app.database.pool())
    .await
    .unwrap();
    assert_eq!(stored.event_type, "ExampleItemCreated");
    assert_eq!(stored.payload["name"], "Z outboxa");
    assert!(stored.processed_at.is_none());

    let processed = app.outbox_processor().process_batch().await.unwrap();

    assert!(processed > 0);
    let pending = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM outbox_messages WHERE processed_at IS NULL"#
    )
    .fetch_one(app.database.pool())
    .await
    .unwrap();
    assert_eq!(pending, 0);
}

struct BrokenBroker;

#[async_trait]
impl OutboxPublisher for BrokenBroker {
    async fn publish(&self, _message: &OutboxMessage) -> Result<(), PublishError> {
        Err("broker unavailable".into())
    }
}

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_768_471_200).unwrap()
    }
}

#[tokio::test]
async fn failed_publishing_is_retried_until_max_attempts() {
    let app = TestApp::start().await;
    let created = app
        .post(
            "/api/example-items",
            Some(r#"{"name":"Nie dojdzie"}"#),
            Some(&auth(&[ExampleItemsWrite::NAME])),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let processor = OutboxProcessor::new(
        app.database.clone(),
        Arc::new(BrokenBroker),
        Arc::new(FixedClock),
        OutboxOptions {
            enabled: false,
            max_attempts: 2,
            ..OutboxOptions::default()
        },
    );

    assert_eq!(processor.process_batch().await.unwrap(), 1);
    assert_eq!(processor.process_batch().await.unwrap(), 1);
    assert_eq!(
        processor.process_batch().await.unwrap(),
        0,
        "gives up after max attempts"
    );

    let failed = sqlx::query!("SELECT attempts, last_error, processed_at FROM outbox_messages")
        .fetch_one(app.database.pool())
        .await
        .unwrap();
    assert_eq!(failed.attempts, 2);
    assert_eq!(failed.last_error.as_deref(), Some("broker unavailable"));
    assert!(failed.processed_at.is_none());
}

#[tokio::test]
async fn background_dispatcher_publishes_and_can_be_disabled() {
    let app = TestApp::start().await;
    let processor = |enabled| {
        OutboxProcessor::new(
            app.database.clone(),
            Arc::new(LoggingOutboxPublisher),
            Arc::new(FixedClock),
            OutboxOptions {
                enabled,
                poll_interval: Duration::from_millis(100),
                ..OutboxOptions::default()
            },
        )
    };
    assert!(
        spawn_dispatcher(processor(false)).is_none(),
        "OUTBOX_ENABLED=false"
    );

    let dispatcher = spawn_dispatcher(processor(true)).unwrap();
    let created = app
        .post(
            "/api/example-items",
            Some(r#"{"name":"W tle"}"#),
            Some(&auth(&[ExampleItemsWrite::NAME])),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);

    let mut pending = 1;
    for _ in 0..50 {
        pending = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM outbox_messages WHERE processed_at IS NULL"#
        )
        .fetch_one(app.database.pool())
        .await
        .unwrap();
        if pending == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    dispatcher.abort();
    assert_eq!(
        pending, 0,
        "the dispatcher published the event in the background"
    );
}
