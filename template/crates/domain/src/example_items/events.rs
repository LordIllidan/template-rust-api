//! Domain events of `ExampleItem`: immutable facts named `<Entity><PastTenseVerb>`.

use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::common::DomainEvent;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExampleItemCreated {
    pub item_id: Uuid,
    pub name: String,
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExampleItemCompleted {
    pub item_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
}

/// Every event the aggregate can raise. Serialized without a tag: the outbox stores the type name
/// ([`DomainEvent::event_type`]) next to the payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum ExampleItemEvent {
    Created(ExampleItemCreated),
    Completed(ExampleItemCompleted),
}

impl DomainEvent for ExampleItemEvent {
    fn event_type(&self) -> &'static str {
        match self {
            Self::Created(_) => "ExampleItemCreated",
            Self::Completed(_) => "ExampleItemCompleted",
        }
    }

    fn occurred_at(&self) -> OffsetDateTime {
        match self {
            Self::Created(event) => event.occurred_at,
            Self::Completed(event) => event.occurred_at,
        }
    }
}
