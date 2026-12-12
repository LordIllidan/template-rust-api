//! `OpenAPI` document generated from code (utoipa). `just build` writes it to docs/api/openapi.json
//! (the committed contract); tests/architecture checks API standards on that file.

use utoipa::OpenApi;
use utoipa::openapi::path::Operation;
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityRequirement, SecurityScheme};
use utoipa::openapi::{ContentBuilder, Ref, RefOr, Response, ResponseBuilder};
use utoipa_axum::router::OpenApiRouter;

use super::problem::{PROBLEM_JSON, ProblemDetails};
use super::{AppState, SERVICE_NAME};
use crate::features;

const BEARER: &str = "Bearer";

#[derive(OpenApi)]
#[openapi(components(schemas(ProblemDetails)))]
struct ApiDoc;

/// Business endpoints with their `OpenAPI` operations.
pub(crate) fn api_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(ApiDoc::openapi()).merge(features::router())
}

/// The complete document: operations + standard error responses + bearer security.
#[must_use]
pub fn document() -> utoipa::openapi::OpenApi {
    let (_, mut document) = api_router().split_for_parts();
    SERVICE_NAME.clone_into(&mut document.info.title);
    "1".clone_into(&mut document.info.version);
    document.info.description = None;
    document.info.license = None;
    document.info.contact = None;

    for item in document.paths.paths.values_mut() {
        for operation in [
            &mut item.get,
            &mut item.put,
            &mut item.post,
            &mut item.delete,
            &mut item.patch,
        ]
        .into_iter()
        .flatten()
        {
            add_standard_problems(operation);
        }
    }

    let components = document.components.get_or_insert_with(Default::default);
    components.add_security_scheme(
        BEARER,
        SecurityScheme::Http(
            HttpBuilder::new()
                .scheme(HttpAuthScheme::Bearer)
                .bearer_format("JWT")
                .description(Some(
                    "Access token issued by the identity provider (forwarded by the API gateway).",
                ))
                .build(),
        ),
    );
    document.security = Some(vec![SecurityRequirement::new::<&str, [&str; 0], &str>(
        BEARER,
        [],
    )]);
    document
}

/// Pretty JSON with a trailing newline: the content of docs/api/openapi.json.
#[must_use]
pub fn document_json() -> String {
    let mut json = serde_json::to_string_pretty(&document()).unwrap_or_default();
    json.push('\n');
    json
}

/// Every operation can fail with 401, 403 and 500 (authentication, scope, unexpected).
fn add_standard_problems(operation: &mut Operation) {
    for (status, description) in [
        ("401", "Missing or invalid bearer token"),
        ("403", "The token lacks the required scope"),
        ("500", "Unexpected error"),
    ] {
        operation
            .responses
            .responses
            .entry(status.to_owned())
            .or_insert_with(|| RefOr::T(problem_response(description)));
    }
}

fn problem_response(description: &str) -> Response {
    ResponseBuilder::new()
        .description(description)
        .content(
            PROBLEM_JSON,
            ContentBuilder::new()
                .schema(Some(Ref::from_schema_name("ProblemDetails")))
                .build(),
        )
        .build()
}
