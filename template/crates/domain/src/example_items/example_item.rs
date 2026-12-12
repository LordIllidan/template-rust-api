use time::OffsetDateTime;
use uuid::Uuid;

use super::errors;
use super::events::{ExampleItemCompleted, ExampleItemCreated, ExampleItemEvent};
use crate::common::{DomainError, new_id, normalize};

pub const NAME_MAX_LENGTH: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExampleItemStatus {
    New,
    Done,
}

impl ExampleItemStatus {
    /// Stored representation (database column `status`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Done => "done",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "new" => Some(Self::New),
            "done" => Some(Self::Done),
            _ => None,
        }
    }
}

/// Example aggregate. State changes only through methods that enforce the rules (private fields,
/// checked by tests/architecture). Time is passed in (never read from the clock) and normalized.
#[derive(Debug, Clone, PartialEq)]
pub struct ExampleItem {
    id: Uuid,
    name: String,
    status: ExampleItemStatus,
    created_at: OffsetDateTime,
    completed_at: Option<OffsetDateTime>,
    events: Vec<ExampleItemEvent>,
}

impl ExampleItem {
    pub fn create(name: &str, now: OffsetDateTime) -> Result<Self, DomainError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(errors::name_required());
        }
        if trimmed.chars().count() > NAME_MAX_LENGTH {
            return Err(errors::name_too_long());
        }

        let created_at = normalize(now);
        let id = new_id(created_at);
        let event = ExampleItemCreated {
            item_id: id,
            name: trimmed.to_owned(),
            occurred_at: created_at,
        };
        Ok(Self {
            id,
            name: trimmed.to_owned(),
            status: ExampleItemStatus::New,
            created_at,
            completed_at: None,
            events: vec![ExampleItemEvent::Created(event)],
        })
    }

    /// Rebuilds an item from storage (persistence adapters only): no rules run, no events are raised.
    #[must_use]
    pub fn restore(
        id: Uuid,
        name: String,
        status: ExampleItemStatus,
        created_at: OffsetDateTime,
        completed_at: Option<OffsetDateTime>,
    ) -> Self {
        Self {
            id,
            name,
            status,
            created_at,
            completed_at,
            events: Vec::new(),
        }
    }

    pub fn complete(&mut self, now: OffsetDateTime) -> Result<(), DomainError> {
        if self.status == ExampleItemStatus::Done {
            return Err(errors::already_done());
        }

        let completed_at = normalize(now);
        self.status = ExampleItemStatus::Done;
        self.completed_at = Some(completed_at);
        self.events
            .push(ExampleItemEvent::Completed(ExampleItemCompleted {
                item_id: self.id,
                occurred_at: completed_at,
            }));
        Ok(())
    }

    #[must_use]
    pub fn id(&self) -> Uuid {
        self.id
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn status(&self) -> ExampleItemStatus {
        self.status
    }

    #[must_use]
    pub fn created_at(&self) -> OffsetDateTime {
        self.created_at
    }

    #[must_use]
    pub fn completed_at(&self) -> Option<OffsetDateTime> {
        self.completed_at
    }

    /// Events raised since the last save. The repository stores them in the outbox in the same
    /// transaction as the state change, then calls [`Self::clear_events`].
    #[must_use]
    pub fn pending_events(&self) -> &[ExampleItemEvent] {
        &self.events
    }

    pub fn clear_events(&mut self) {
        self.events.clear();
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;
    use crate::common::{DomainEvent, ErrorKind};

    fn now() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp_nanos(1_768_471_200_123_456_789).unwrap()
    }

    #[test]
    fn create_trims_name_normalizes_time_and_raises_created() {
        let item = ExampleItem::create("  Pierwszy  ", now()).unwrap();

        assert_eq!(item.name(), "Pierwszy");
        assert_eq!(item.status(), ExampleItemStatus::New);
        assert_eq!(item.created_at(), normalize(now()));
        assert_eq!(item.completed_at(), None);
        assert_eq!(item.id().get_version_num(), 7);
        let [event] = item.pending_events() else {
            panic!("expected exactly one event")
        };
        assert_eq!(event.event_type(), "ExampleItemCreated");
        assert_eq!(event.occurred_at(), item.created_at());
    }

    #[test]
    fn create_rejects_blank_name() {
        let error = ExampleItem::create("   ", now()).unwrap_err();

        assert_eq!(error.code, errors::NAME_REQUIRED);
        assert_eq!(error.kind, ErrorKind::Validation);
    }

    #[test]
    fn create_accepts_max_length_and_rejects_longer_names() {
        assert!(ExampleItem::create(&"a".repeat(NAME_MAX_LENGTH), now()).is_ok());

        let error = ExampleItem::create(&"a".repeat(NAME_MAX_LENGTH + 1), now()).unwrap_err();

        assert_eq!(error.code, errors::NAME_TOO_LONG);
    }

    #[test]
    fn complete_marks_done_and_raises_completed() {
        let mut item = ExampleItem::create("Pierwszy", now()).unwrap();
        item.clear_events();
        let later = now() + Duration::hours(1);

        item.complete(later).unwrap();

        assert_eq!(item.status(), ExampleItemStatus::Done);
        assert_eq!(item.completed_at(), Some(normalize(later)));
        let [event] = item.pending_events() else {
            panic!("expected exactly one event")
        };
        assert_eq!(event.event_type(), "ExampleItemCompleted");
        assert_eq!(event.occurred_at(), normalize(later));
    }

    #[test]
    fn complete_twice_is_a_conflict() {
        let mut item = ExampleItem::create("Pierwszy", now()).unwrap();
        item.complete(now()).unwrap();

        let error = item.complete(now()).unwrap_err();

        assert_eq!(error, errors::already_done());
        assert_eq!(error.kind, ErrorKind::Conflict);
    }

    #[test]
    fn restore_raises_no_events() {
        let item = ExampleItem::restore(
            new_id(now()),
            "Zapisany".to_owned(),
            ExampleItemStatus::Done,
            now(),
            Some(now()),
        );

        assert_eq!(item.pending_events(), []);
        assert_eq!(item.status(), ExampleItemStatus::Done);
    }

    #[test]
    fn status_round_trips_through_its_stored_form() {
        for status in [ExampleItemStatus::New, ExampleItemStatus::Done] {
            assert_eq!(ExampleItemStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(ExampleItemStatus::parse("unknown"), None);
    }

    #[test]
    fn not_found_names_the_id() {
        let id = new_id(now());

        let error = errors::not_found(id);

        assert_eq!(error.kind, ErrorKind::NotFound);
        assert!(error.message.contains(&id.to_string()));
    }
}
