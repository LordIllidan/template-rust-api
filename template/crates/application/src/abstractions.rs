//! Ports shared by all features.

use time::OffsetDateTime;

/// Source of the current time. Inject it; reading the system clock directly is banned (clippy.toml)
/// so that time-dependent rules are testable.
pub trait Clock: Send + Sync {
    fn now(&self) -> OffsetDateTime;
}
