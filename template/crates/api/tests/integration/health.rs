//! Health endpoints and the `OpenAPI` document are anonymous.

use axum::http::StatusCode;

use crate::support::TestApp;

#[tokio::test]
async fn health_endpoints_are_anonymous_and_healthy() {
    let app = TestApp::start().await;

    for path in ["/healthz/live", "/healthz/ready"] {
        assert_eq!(app.get(path, None).await.status, StatusCode::OK, "{path}");
    }
}

#[tokio::test]
async fn readiness_fails_when_the_database_is_down() {
    let app = TestApp::start().await;
    app.database.pool().close().await;

    app.get("/healthz/ready", None)
        .await
        .assert_problem(StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn openapi_document_is_served_anonymously() {
    let app = TestApp::start().await;

    let response = app.get("/openapi/v1.json", None).await;

    assert_eq!(response.status, StatusCode::OK);
    assert!(response.json::<serde_json::Value>()["paths"].is_object());
}
