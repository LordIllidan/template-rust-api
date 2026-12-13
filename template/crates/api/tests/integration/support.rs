//! Test host: like production, except authentication ([`TestAuthenticator`]) and the background
//! outbox dispatcher (off: tests run the processor explicitly).

use std::sync::Arc;
use std::time::Duration;

use api::hosting::auth::{Authenticator, Principal};
use api::hosting::{AppState, router};
use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use infrastructure::Database;
use infrastructure::outbox::{LoggingOutboxPublisher, OutboxOptions, OutboxProcessor};
use serde::de::DeserializeOwned;
use serde_json::Value;
use testcontainers::core::{IntoContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, GenericImage, ImageExt};
use tower::ServiceExt;

// Same version as production and compose.yaml. Keep in sync.
const POSTGRES_IMAGE: &str = "postgres";
const POSTGRES_TAG: &str =
    "18.7-alpine@sha256:160c9d77c84f677c94b26bd4756374f9e5a482a2d225b727776e4d8ad864bf58";

pub struct TestApp {
    router: Router,
    pub database: Database,
    adapters: infrastructure::Adapters,
    _container: ContainerAsync<GenericImage>,
}

impl TestApp {
    /// Starts PostgreSQL (one container per test: isolated data), applies migrations.
    pub async fn start() -> Self {
        let container = GenericImage::new(POSTGRES_IMAGE, POSTGRES_TAG)
            .with_exposed_port(5432.tcp())
            .with_wait_for(WaitFor::message_on_stdout(
                "PostgreSQL init process complete; ready for start up.",
            ))
            .with_env_var("POSTGRES_PASSWORD", "test")
            .start()
            .await
            .expect("PostgreSQL container (is Docker running?)");
        let host = container.get_host().await.unwrap();
        let port = container.get_host_port_ipv4(5432.tcp()).await.unwrap();
        let url = format!("postgres://postgres:test@{host}:{port}/postgres");

        let database = connect(&url).await;
        database.migrate().await.unwrap();
        let adapters = infrastructure::adapters(&database);
        let state = AppState {
            example_items: adapters.example_items.clone(),
            clock: adapters.clock.clone(),
            authenticator: Arc::new(TestAuthenticator),
            readiness: Arc::new(database.clone()),
        };
        Self {
            router: router(state),
            database,
            adapters,
            _container: container,
        }
    }

    pub fn outbox_processor(&self) -> OutboxProcessor {
        OutboxProcessor::new(
            self.database.clone(),
            Arc::new(LoggingOutboxPublisher),
            self.adapters.clock.clone(),
            OutboxOptions {
                enabled: false,
                ..OutboxOptions::default()
            },
        )
    }

    pub async fn get(&self, path: &str, authorization: Option<&str>) -> TestResponse {
        self.send(
            request("GET", path, authorization)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    pub async fn post(
        &self,
        path: &str,
        json: Option<&str>,
        authorization: Option<&str>,
    ) -> TestResponse {
        let builder = request("POST", path, authorization);
        let request = match json {
            Some(json) => builder
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(json.to_owned())),
            None => builder.body(Body::empty()),
        };
        self.send(request.unwrap()).await
    }

    async fn send(&self, request: Request<Body>) -> TestResponse {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        TestResponse {
            status,
            headers,
            body,
        }
    }
}

/// `Authorization: Test <user-id>|<scope> <scope>` for [`TestAuthenticator`].
pub fn auth(scopes: &[&str]) -> String {
    format!("Test test-user|{}", scopes.join(" "))
}

fn request(method: &str, path: &str, authorization: Option<&str>) -> axum::http::request::Builder {
    let builder = Request::builder().method(method).uri(path);
    match authorization {
        Some(value) => builder.header(AUTHORIZATION, value),
        None => builder,
    }
}

/// The container accepts connections shortly after the init message: retry briefly.
async fn connect(url: &str) -> Database {
    let mut last_error = None;
    for _ in 0..50 {
        match Database::connect(url).await {
            Ok(database) => return database,
            Err(error) => last_error = Some(error),
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("PostgreSQL did not accept connections: {last_error:?}");
}

pub struct TestResponse {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl TestResponse {
    pub fn json<T: DeserializeOwned>(&self) -> T {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(&self.body)))
    }

    /// Asserts an RFC 9457 problem details response and returns it.
    pub fn assert_problem(&self, status: StatusCode) -> Value {
        assert_eq!(
            self.status,
            status,
            "{}",
            String::from_utf8_lossy(&self.body)
        );
        assert_eq!(self.headers[CONTENT_TYPE], "application/problem+json");
        let problem: Value = self.json();
        assert_eq!(problem["status"], status.as_u16());
        assert!(
            problem["traceId"].as_str().is_some_and(|id| !id.is_empty()),
            "problem details carry the trace id for support"
        );
        problem
    }
}

/// Authenticates `Test <user-id>|<scopes>`; anything else is anonymous.
struct TestAuthenticator;

#[async_trait]
impl Authenticator for TestAuthenticator {
    async fn authenticate(&self, authorization: &str) -> Option<Principal> {
        let (subject, scopes) = authorization.strip_prefix("Test ")?.split_once('|')?;
        Some(Principal {
            subject: subject.to_owned(),
            scopes: scopes.split_whitespace().map(str::to_owned).collect(),
        })
    }
}
