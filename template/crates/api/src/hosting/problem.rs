//! Errors as RFC 9457 problem details (`application/problem+json`) with `traceId`, one mapping for
//! all endpoints. Handlers return [`ApiError`]; [`problem_details`] renders it and also turns
//! framework responses (unknown route, wrong method, panics) into the same shape.

use std::collections::BTreeMap;
use std::sync::Arc;

use application::AppError;
use application::abstractions::Clock;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE, WWW_AUTHENTICATE};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use domain::common::{ErrorKind, new_id};
use opentelemetry::trace::TraceContextExt;
use serde::Serialize;
use tracing_opentelemetry::OpenTelemetrySpanExt;
use utoipa::ToSchema;

pub const PROBLEM_JSON: &str = "application/problem+json";

/// RFC 9457 problem details. Every 4xx/5xx response of this API has this shape.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProblemDetails {
    #[serde(rename = "type")]
    pub problem_type: String,
    pub title: String,
    pub status: u16,
    /// Trace id of the request: quote it when reporting a problem (logs, traces).
    pub trace_id: String,
    /// Stable machine-readable code of a domain error, e.g. `example_item.already_done`.
    /// Clients branch on `code`, never on `title`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Field errors of an invalid request (400), keyed by camelCase field name (`$` = whole body).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<BTreeMap<String, Vec<String>>>,
}

/// Failure of an endpoint. Never put exception messages or internals into a response.
#[derive(Debug)]
pub enum ApiError {
    App(AppError),
    /// 400 with field errors.
    Validation(BTreeMap<String, Vec<String>>),
    /// Request rejected by the framework before validation (e.g. 415 wrong content type).
    Rejected(StatusCode),
    Unauthorized,
    Forbidden,
}

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        Self::App(error)
    }
}

/// Problem waiting for its trace id; [`problem_details`] serializes it.
#[derive(Debug, Clone)]
struct PendingProblem {
    status: StatusCode,
    title: String,
    code: Option<String>,
    errors: Option<BTreeMap<String, Vec<String>>>,
}

impl PendingProblem {
    fn new(status: StatusCode, title: impl Into<String>) -> Self {
        Self {
            status,
            title: title.into(),
            code: None,
            errors: None,
        }
    }

    fn for_status(status: StatusCode) -> Self {
        Self::new(status, status.canonical_reason().unwrap_or("Error"))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let problem = match self {
            Self::App(AppError::Domain(error)) => {
                let status = match error.kind {
                    ErrorKind::Validation => StatusCode::BAD_REQUEST,
                    ErrorKind::NotFound => StatusCode::NOT_FOUND,
                    ErrorKind::Conflict => StatusCode::CONFLICT,
                };
                PendingProblem {
                    code: Some(error.code.to_owned()),
                    ..PendingProblem::new(status, error.message)
                }
            }
            Self::App(AppError::Unexpected(error)) => {
                tracing::error!(error = %error, "unexpected failure");
                PendingProblem::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "An unexpected error occurred.",
                )
            }
            Self::Validation(errors) => PendingProblem {
                errors: Some(errors),
                ..PendingProblem::new(
                    StatusCode::BAD_REQUEST,
                    "One or more validation errors occurred.",
                )
            },
            Self::Rejected(status) => PendingProblem::for_status(status),
            Self::Unauthorized => PendingProblem::for_status(StatusCode::UNAUTHORIZED),
            Self::Forbidden => PendingProblem::for_status(StatusCode::FORBIDDEN),
        };
        let mut response = problem.status.into_response();
        if problem.status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response.extensions_mut().insert(problem);
        response
    }
}

/// Middleware: renders [`ApiError`]s and converts every other error response without a problem
/// body (unknown route, method not allowed, panic) into problem details with the request trace id.
pub async fn problem_details(
    State(clock): State<Arc<dyn Clock>>,
    request: Request,
    next: Next,
) -> Response {
    let trace_id = current_trace_id(clock.as_ref());
    let mut response = next.run(request).await;

    let problem = match response.extensions_mut().remove::<PendingProblem>() {
        Some(problem) => problem,
        None if is_error(response.status()) && !is_problem_json(&response) => {
            PendingProblem::for_status(response.status())
        }
        None => return response,
    };

    let body = ProblemDetails {
        problem_type: "about:blank".to_owned(),
        title: problem.title,
        status: problem.status.as_u16(),
        trace_id,
        code: problem.code,
        errors: problem.errors,
    };
    let (mut parts, _) = response.into_parts();
    parts.status = problem.status;
    parts.headers.remove(CONTENT_LENGTH);
    parts
        .headers
        .insert(CONTENT_TYPE, HeaderValue::from_static(PROBLEM_JSON));
    let json = serde_json::to_vec(&body).unwrap_or_default();
    Response::from_parts(parts, Body::from(json))
}

fn is_error(status: StatusCode) -> bool {
    status.is_client_error() || status.is_server_error()
}

fn is_problem_json(response: &Response) -> bool {
    response
        .headers()
        .get(CONTENT_TYPE)
        .is_some_and(|value| value.as_bytes().starts_with(PROBLEM_JSON.as_bytes()))
}

/// OpenTelemetry trace id of the request span; a fresh id when tracing is not exported.
fn current_trace_id(clock: &dyn Clock) -> String {
    let context = tracing::Span::current().context();
    let span = context.span();
    let span_context = span.span_context();
    if span_context.is_valid() {
        span_context.trace_id().to_string()
    } else {
        new_id(clock.now()).simple().to_string()
    }
}
