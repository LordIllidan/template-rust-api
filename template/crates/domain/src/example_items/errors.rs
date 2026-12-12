//! All expected failures of [`super::ExampleItem`]. Codes are part of the API contract.

use uuid::Uuid;

use super::NAME_MAX_LENGTH;
use crate::common::DomainError;

pub const NAME_REQUIRED: &str = "example_item.name_required";
pub const NAME_TOO_LONG: &str = "example_item.name_too_long";
pub const ALREADY_DONE: &str = "example_item.already_done";
pub const NOT_FOUND: &str = "example_item.not_found";

#[must_use]
pub fn name_required() -> DomainError {
    DomainError::validation(NAME_REQUIRED, "Name is required.")
}

#[must_use]
pub fn name_too_long() -> DomainError {
    DomainError::validation(
        NAME_TOO_LONG,
        format!("Name must have at most {NAME_MAX_LENGTH} characters."),
    )
}

#[must_use]
pub fn already_done() -> DomainError {
    DomainError::conflict(ALREADY_DONE, "The item is already done.")
}

#[must_use]
pub fn not_found(id: Uuid) -> DomainError {
    DomainError::not_found(NOT_FOUND, format!("Item '{id}' does not exist."))
}
