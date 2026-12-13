//! Contract-level tests of the `ExampleItems` endpoints: status codes, headers, problem details,
//! persistence round trip.

use api::features::example_items::{
    ExampleItemResponse, ExampleItemStatus, ExampleItemsRead, ExampleItemsWrite,
};
use api::hosting::auth::Scope;
use axum::http::StatusCode;
use axum::http::header::LOCATION;
use domain::example_items::errors;

use crate::support::{TestApp, auth};

const PATH: &str = "/api/example-items";

fn read_write() -> String {
    auth(&[ExampleItemsRead::NAME, ExampleItemsWrite::NAME])
}

async fn create(app: &TestApp, name: &str) -> ExampleItemResponse {
    let response = app
        .post(
            PATH,
            Some(&format!(r#"{{"name":"{name}"}}"#)),
            Some(&read_write()),
        )
        .await;
    assert_eq!(response.status, StatusCode::CREATED);
    response.json()
}

#[tokio::test]
async fn create_returns_created_with_location_and_item_can_be_read() {
    let app = TestApp::start().await;

    let response = app
        .post(PATH, Some(r#"{"name":"Pierwszy"}"#), Some(&read_write()))
        .await;

    assert_eq!(response.status, StatusCode::CREATED);
    let created: ExampleItemResponse = response.json();
    assert_eq!(created.status, ExampleItemStatus::New);
    let location = response.headers[LOCATION].to_str().unwrap().to_owned();
    assert_eq!(location, format!("{PATH}/{}", created.id));

    let read = app.get(&location, Some(&read_write())).await;
    assert_eq!(read.status, StatusCode::OK);
    assert_eq!(read.json::<ExampleItemResponse>(), created);
}

#[tokio::test]
async fn list_returns_items_newest_first() {
    let app = TestApp::start().await;
    let first = create(&app, "Pierwszy").await;
    let second = create(&app, "Drugi").await;

    let items: Vec<ExampleItemResponse> = app.get(PATH, Some(&read_write())).await.json();

    assert_eq!(items, [second, first]);
}

#[tokio::test]
async fn create_with_invalid_body_returns_validation_problem_with_field_errors() {
    let app = TestApp::start().await;

    for body in [r"{}", r#"{"name":"   "}"#, r#"{"name":null}"#] {
        let problem = app
            .post(PATH, Some(body), Some(&read_write()))
            .await
            .assert_problem(StatusCode::BAD_REQUEST);

        assert!(
            problem["errors"]["name"].is_array(),
            "clients show field errors next to the inputs: {body} -> {problem}"
        );
    }
    let malformed = app.post(PATH, Some("{"), Some(&read_write())).await;
    malformed.assert_problem(StatusCode::BAD_REQUEST);
    let without_body = app.post(PATH, None, Some(&read_write())).await;
    without_body.assert_problem(StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

#[tokio::test]
async fn get_unknown_id_returns_not_found_problem() {
    let app = TestApp::start().await;

    let problem = app
        .get(
            &format!("{PATH}/0195f0a0-0000-7000-8000-000000000000"),
            Some(&read_write()),
        )
        .await
        .assert_problem(StatusCode::NOT_FOUND);

    assert_eq!(problem["code"], errors::NOT_FOUND);
}

#[tokio::test]
async fn complete_twice_returns_conflict_problem() {
    let app = TestApp::start().await;
    let item = create(&app, "Do zrobienia").await;
    let complete = format!("{PATH}/{}/complete", item.id);

    let first = app.post(&complete, None, Some(&read_write())).await;
    let second = app.post(&complete, None, Some(&read_write())).await;

    assert_eq!(first.status, StatusCode::NO_CONTENT);
    let problem = second.assert_problem(StatusCode::CONFLICT);
    assert_eq!(problem["code"], errors::ALREADY_DONE);
    let read: ExampleItemResponse = app
        .get(&format!("{PATH}/{}", item.id), Some(&read_write()))
        .await
        .json();
    assert_eq!(read.status, ExampleItemStatus::Done);
    assert!(read.completed_at.is_some());
}

#[tokio::test]
async fn anonymous_caller_is_rejected() {
    let app = TestApp::start().await;

    let response = app.get(PATH, None).await;

    response.assert_problem(StatusCode::UNAUTHORIZED);
    assert_eq!(response.headers["www-authenticate"], "Bearer");
    app.get(PATH, Some("Bearer forged"))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn caller_without_write_scope_can_read_but_not_create() {
    let app = TestApp::start().await;
    let reader = auth(&[ExampleItemsRead::NAME]);

    assert_eq!(app.get(PATH, Some(&reader)).await.status, StatusCode::OK);
    app.post(PATH, Some(r#"{"name":"Nie wolno"}"#), Some(&reader))
        .await
        .assert_problem(StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn unknown_route_and_wrong_method_are_problem_details() {
    let app = TestApp::start().await;

    app.get("/api/unknown", Some(&read_write()))
        .await
        .assert_problem(StatusCode::NOT_FOUND);
    app.post(
        &format!("{PATH}/0195f0a0-0000-7000-8000-000000000000"),
        None,
        Some(&read_write()),
    )
    .await
    .assert_problem(StatusCode::METHOD_NOT_ALLOWED);
}
