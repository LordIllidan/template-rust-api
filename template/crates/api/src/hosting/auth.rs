//! Authentication (required by default for business endpoints) and per-endpoint OAuth scopes.

use std::marker::PhantomData;
use std::sync::Arc;

use async_trait::async_trait;
use axum::extract::{FromRequestParts, Request, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::problem::ApiError;

/// The authenticated caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    pub subject: String,
    pub scopes: Vec<String>,
}

impl Principal {
    #[must_use]
    pub fn has_scope(&self, scope: &str) -> bool {
        self.scopes.iter().any(|granted| granted == scope)
    }
}

/// Validates the `Authorization` header. Production: [`super::jwt::JwtAuthenticator`] (bearer
/// JWT from the identity provider, forwarded by the gateway). Tests plug in their own.
#[async_trait]
pub trait Authenticator: Send + Sync {
    /// `None` = not authenticated (missing, malformed, expired or forged credentials).
    async fn authenticate(&self, authorization: &str) -> Option<Principal>;
}

/// Middleware on every business route: no valid credentials -> 401 problem details.
pub async fn authenticate(
    State(authenticator): State<Arc<dyn Authenticator>>,
    mut request: Request,
    next: Next,
) -> Response {
    let header = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok());
    let principal = match header {
        Some(header) => authenticator.authenticate(header).await,
        None => None,
    };
    match principal {
        Some(principal) => {
            request.extensions_mut().insert(principal);
            next.run(request).await
        }
        None => ApiError::Unauthorized.into_response(),
    }
}

/// OAuth scope of a group of endpoints (`<feature>.read` / `<feature>.write`).
pub trait Scope {
    const NAME: &'static str;
}

/// Extractor that every business endpoint takes first: 403 problem details unless the caller has
/// scope `S`. Document the same scope in `#[utoipa::path(security(("Bearer" = ["..."])))]`
/// (checked by tests/architecture on docs/api/openapi.json).
pub struct RequireScope<S: Scope>(pub Principal, PhantomData<fn() -> S>);

impl<S, St> FromRequestParts<St> for RequireScope<S>
where
    S: Scope,
    St: Send + Sync,
{
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &St,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let result = match parts.extensions.get::<Principal>() {
            None => Err(ApiError::Unauthorized),
            Some(principal) if principal.has_scope(S::NAME) => {
                Ok(Self(principal.clone(), PhantomData))
            }
            Some(_) => Err(ApiError::Forbidden),
        };
        std::future::ready(result)
    }
}
