use std::error::Error;

use domain::common::DomainError;

/// Outcome of a failed use case: an expected domain failure (mapped to 400/404/409 problem details)
/// or an unexpected one (I/O, bugs: logged, mapped to 500 without details).
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error("unexpected failure: {0}")]
    Unexpected(#[source] Box<dyn Error + Send + Sync>),
}

impl AppError {
    pub fn unexpected(error: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self::Unexpected(error.into())
    }
}
