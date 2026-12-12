//! Building blocks shared by all aggregates.

mod error;
mod event;
mod id;
mod timestamp;

pub use error::{DomainError, ErrorKind};
pub use event::DomainEvent;
pub use id::new_id;
pub use timestamp::normalize;
