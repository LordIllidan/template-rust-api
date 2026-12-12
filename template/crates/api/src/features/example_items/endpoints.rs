//! HTTP adapter of the `ExampleItems` feature: binds input, calls one use case handler, maps the
//! result. No business logic here. Standards (checked on docs/api/openapi.json):
//! docs/references/api-standards.md.

use application::example_items::{
    complete_example_item, create_example_item, get_example_item, list_example_items,
};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::header::LOCATION;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use super::contracts::{CreateExampleItemRequest, ExampleItemResponse};
use super::scopes::{ExampleItemsRead, ExampleItemsWrite};
use crate::hosting::AppState;
use crate::hosting::auth::RequireScope;
use crate::hosting::problem::{ApiError, ProblemDetails};
use crate::hosting::validation::ValidatedJson;

const BASE_PATH: &str = "/api/example-items";
const TAG: &str = "ExampleItems";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_example_items, create_example_item))
        .routes(routes!(get_example_item))
        .routes(routes!(complete_example_item))
}

/// List items, newest first
#[utoipa::path(
    get,
    path = "/api/example-items",
    operation_id = "ListExampleItems",
    tag = TAG,
    security(("Bearer" = ["example-items.read"])),
    responses((status = 200, description = "Items, newest first", body = [ExampleItemResponse]))
)]
async fn list_example_items(
    _scope: RequireScope<ExampleItemsRead>,
    State(state): State<AppState>,
) -> Result<Json<Vec<ExampleItemResponse>>, ApiError> {
    let handler = list_example_items::Handler::new(state.example_items.clone());
    let items = handler.handle(list_example_items::Query).await?;
    Ok(Json(items.iter().map(ExampleItemResponse::from).collect()))
}

/// Get one item
#[utoipa::path(
    get,
    path = "/api/example-items/{id}",
    operation_id = "GetExampleItem",
    tag = TAG,
    params(("id" = Uuid, Path, description = "Item id")),
    security(("Bearer" = ["example-items.read"])),
    responses(
        (status = 200, description = "The item", body = ExampleItemResponse),
        (status = 404, description = "No such item", body = ProblemDetails, content_type = "application/problem+json")
    )
)]
async fn get_example_item(
    _scope: RequireScope<ExampleItemsRead>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<ExampleItemResponse>, ApiError> {
    let handler = get_example_item::Handler::new(state.example_items.clone());
    let item = handler.handle(get_example_item::Query { id }).await?;
    Ok(Json(ExampleItemResponse::from(&item)))
}

/// Create an item
#[utoipa::path(
    post,
    path = "/api/example-items",
    operation_id = "CreateExampleItem",
    tag = TAG,
    request_body = CreateExampleItemRequest,
    security(("Bearer" = ["example-items.write"])),
    responses(
        (status = 201, description = "Created; `Location` points to the item", body = ExampleItemResponse),
        (status = 400, description = "Invalid request (field errors in `errors`)", body = ProblemDetails, content_type = "application/problem+json")
    )
)]
async fn create_example_item(
    _scope: RequireScope<ExampleItemsWrite>,
    State(state): State<AppState>,
    ValidatedJson(request): ValidatedJson<CreateExampleItemRequest>,
) -> Result<
    (
        StatusCode,
        [(axum::http::HeaderName, String); 1],
        Json<ExampleItemResponse>,
    ),
    ApiError,
> {
    let handler =
        create_example_item::Handler::new(state.example_items.clone(), state.clock.clone());
    let command = create_example_item::Command {
        name: request.name.unwrap_or_default(),
    };
    let item = handler.handle(command).await?;
    let response = ExampleItemResponse::from(&item);
    let location = format!("{BASE_PATH}/{}", response.id);
    Ok((StatusCode::CREATED, [(LOCATION, location)], Json(response)))
}

/// Mark an item as done
#[utoipa::path(
    post,
    path = "/api/example-items/{id}/complete",
    operation_id = "CompleteExampleItem",
    tag = TAG,
    params(("id" = Uuid, Path, description = "Item id")),
    security(("Bearer" = ["example-items.write"])),
    responses(
        (status = 204, description = "Done"),
        (status = 404, description = "No such item", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 409, description = "Already done (`code`: example_item.already_done)", body = ProblemDetails, content_type = "application/problem+json")
    )
)]
async fn complete_example_item(
    _scope: RequireScope<ExampleItemsWrite>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let handler =
        complete_example_item::Handler::new(state.example_items.clone(), state.clock.clone());
    handler
        .handle(complete_example_item::Command { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
