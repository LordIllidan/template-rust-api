use std::borrow::Cow;

/// Category of an expected failure. The API maps it to an HTTP status (400/404/409).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Validation,
    NotFound,
    Conflict,
}

/// Expected failure (business rule, missing entity). Panics are only for bugs.
/// `code` is stable and machine-readable (clients may branch on it): part of the API contract.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {message}")]
pub struct DomainError {
    pub code: &'static str,
    pub message: Cow<'static, str>,
    pub kind: ErrorKind,
}

impl DomainError {
    #[must_use]
    pub fn validation(code: &'static str, message: impl Into<Cow<'static, str>>) -> Self {
        Self::new(code, message, ErrorKind::Validation)
    }

    #[must_use]
    pub fn not_found(code: &'static str, message: impl Into<Cow<'static, str>>) -> Self {
        Self::new(code, message, ErrorKind::NotFound)
    }

    #[must_use]
    pub fn conflict(code: &'static str, message: impl Into<Cow<'static, str>>) -> Self {
        Self::new(code, message, ErrorKind::Conflict)
    }

    fn new(code: &'static str, message: impl Into<Cow<'static, str>>, kind: ErrorKind) -> Self {
        Self {
            code,
            message: message.into(),
            kind,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors_set_the_kind() {
        assert_eq!(
            DomainError::validation("a", "m").kind,
            ErrorKind::Validation
        );
        assert_eq!(DomainError::not_found("a", "m").kind, ErrorKind::NotFound);
        assert_eq!(DomainError::conflict("a", "m").kind, ErrorKind::Conflict);
        assert_eq!(
            DomainError::conflict("x.y", "Message").to_string(),
            "x.y: Message"
        );
    }
}
