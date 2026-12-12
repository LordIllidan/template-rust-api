//! Structured JSON logs (stdout) + OpenTelemetry traces. Traces are exported over OTLP only when
//! `OTEL_EXPORTER_OTLP_ENDPOINT` is set (collector, Aspire dashboard, LGTM stack). Log level:
//! `RUST_LOG` (default `info`).

use axum::http::{HeaderMap, Request};
use opentelemetry::propagation::Extractor;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry::{global, propagation::TextMapPropagator};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing::Span;
use tracing_opentelemetry::OpenTelemetrySpanExt;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use super::{BoxError, SERVICE_NAME};

const DEFAULT_FILTER: &str = "info,sqlx=warn";

/// Flushes pending spans when dropped (end of `main`).
pub struct Telemetry {
    provider: Option<SdkTracerProvider>,
}

impl Drop for Telemetry {
    fn drop(&mut self) {
        if let Some(provider) = self.provider.take()
            && let Err(error) = provider.shutdown()
        {
            tracing::warn!(error = %error, "flushing traces failed");
        }
    }
}

/// Installs the global subscriber. Call once, at startup.
pub fn init(otlp_endpoint: Option<&str>) -> Result<Telemetry, BoxError> {
    global::set_text_map_propagator(TraceContextPropagator::new());
    let provider = match otlp_endpoint {
        // The exporter reads OTEL_EXPORTER_OTLP_* itself (endpoint, headers, protocol http/protobuf).
        Some(_) => Some(
            SdkTracerProvider::builder()
                .with_batch_exporter(
                    opentelemetry_otlp::SpanExporter::builder()
                        .with_http()
                        .build()?,
                )
                .with_resource(Resource::builder().with_service_name(SERVICE_NAME).build())
                .build(),
        ),
        None => None,
    };
    let traces = provider
        .as_ref()
        .map(|provider| tracing_opentelemetry::layer().with_tracer(provider.tracer(SERVICE_NAME)));

    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER)))
        .with(
            tracing_subscriber::fmt::layer()
                .json()
                .flatten_event(true)
                .with_current_span(true)
                .with_span_list(false),
        )
        .with(traces)
        .try_init()?;
    Ok(Telemetry { provider })
}

/// Server span of one HTTP request; continues the caller's trace (W3C `traceparent`).
pub fn request_span<B>(request: &Request<B>) -> Span {
    let span = tracing::info_span!(
        "http.request",
        otel.kind = "server",
        http.request.method = %request.method(),
        url.path = %request.uri().path(),
    );
    let parent = TraceContextPropagator::new().extract(&HeaderExtractor(request.headers()));
    if let Err(error) = span.set_parent(parent) {
        tracing::debug!(error = %error, "trace context not attached");
    }
    span
}

struct HeaderExtractor<'a>(&'a HeaderMap);

impl Extractor for HeaderExtractor<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(|value| value.to_str().ok())
    }

    fn keys(&self) -> Vec<&str> {
        self.0.keys().map(axum::http::HeaderName::as_str).collect()
    }
}
