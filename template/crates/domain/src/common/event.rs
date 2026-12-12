use time::OffsetDateTime;

/// Something that happened in the domain (past tense, e.g. `ExampleItemCreated`). Raised by
/// aggregates, stored in the outbox in the same transaction as the state change and published to
/// other services. Its serialized shape is a contract: add fields, never rename or remove them.
pub trait DomainEvent: serde::Serialize + Send + Sync {
    /// Event type name, e.g. `ExampleItemCreated`. Part of the integration contract.
    fn event_type(&self) -> &'static str;

    fn occurred_at(&self) -> OffsetDateTime;
}
