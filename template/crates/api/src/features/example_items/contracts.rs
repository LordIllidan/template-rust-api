//! Request/response contracts. Never serialize domain types: map them here.

use domain::example_items::{ExampleItem, ExampleItemStatus as DomainStatus};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;
use validator::{Validate, ValidationError};

/// Body of `POST /api/example-items`. Shape validation here; business rules in the domain.
#[derive(Debug, Deserialize, Validate, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateExampleItemRequest {
    /// Display name: 1-200 characters, not blank.
    // `Option` so that a missing or null name is a field error (400 `errors.name`), not a parse error.
    #[validate(
        required(message = "The name field is required."),
        custom(function = "not_blank", message = "The name field is required."),
        length(max = 200, message = "The name must have at most 200 characters.")
    )]
    // 200 = domain NAME_MAX_LENGTH (literal: attribute syntax); the test below keeps them in sync.
    #[schema(
        required = true,
        nullable = false,
        min_length = 1,
        max_length = 200,
        example = "Pierwszy"
    )]
    pub name: Option<String>,
}

fn not_blank(value: &str) -> Result<(), ValidationError> {
    if value.trim().is_empty() {
        return Err(ValidationError::new("blank"));
    }
    Ok(())
}

/// Public representation of an item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExampleItemResponse {
    pub id: Uuid,
    pub name: String,
    pub status: ExampleItemStatus,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub completed_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum ExampleItemStatus {
    New,
    Done,
}

impl From<&ExampleItem> for ExampleItemResponse {
    fn from(item: &ExampleItem) -> Self {
        Self {
            id: item.id(),
            name: item.name().to_owned(),
            status: match item.status() {
                DomainStatus::New => ExampleItemStatus::New,
                DomainStatus::Done => ExampleItemStatus::Done,
            },
            created_at: item.created_at(),
            completed_at: item.completed_at(),
        }
    }
}

#[cfg(test)]
mod tests {
    use domain::example_items::NAME_MAX_LENGTH;

    use super::*;

    fn request(name: Option<&str>) -> CreateExampleItemRequest {
        CreateExampleItemRequest {
            name: name.map(str::to_owned),
        }
    }

    #[test]
    fn validation_matches_the_domain_limits() {
        assert!(request(Some("Pierwszy")).validate().is_ok());
        assert!(
            request(Some(&"a".repeat(NAME_MAX_LENGTH)))
                .validate()
                .is_ok()
        );
        assert!(
            request(Some(&"a".repeat(NAME_MAX_LENGTH + 1)))
                .validate()
                .is_err()
        );
        assert!(request(Some("   ")).validate().is_err());
        assert!(request(None).validate().is_err());
    }
}
