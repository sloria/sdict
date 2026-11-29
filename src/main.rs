use reqwest::Client;
use sdict::{AppState, build_router};
use sentry::integrations::tracing::{BreadcrumbLayer, ErrorLayer, SpanLayer};
use tracing::{Level, Subscriber};
use tracing_subscriber::filter::{LevelFilter, filter_fn};
use tracing_subscriber::prelude::*;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::{EnvFilter, Layer};

const SPANISHDICT_BASE_URL: &str = "https://www.spanishdict.com";
const SUGGEST_BASE_URL: &str = "https://suggest1.spanishdict.com";

/// Builds Sentry tracing layers matching the legacy `sentry_tracing::layer()` defaults.
fn sentry_layer<S>() -> impl Layer<S>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    SpanLayer::new()
        .with_filter(LevelFilter::INFO)
        .and_then(BreadcrumbLayer::new().with_filter(filter_fn(|metadata| {
            matches!(*metadata.level(), Level::WARN | Level::INFO)
        })))
        .and_then(ErrorLayer::new().with_filter(LevelFilter::ERROR))
}

#[tokio::main]
async fn main() {
    let mut sentry_options = sentry::ClientOptions::new().maybe_release(sentry::release_name!());
    if let Ok(env) = std::env::var("SENTRY_ENV") {
        sentry_options = sentry_options.environment(env);
    }
    let _sentry_guard = sentry::init(sentry_options);

    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let log_format = std::env::var("LOG_FORMAT").unwrap_or_default();

    match log_format.as_str() {
        "json" => {
            tracing_subscriber::registry()
                .with(env_filter)
                .with(tracing_subscriber::fmt::layer().json())
                .with(sentry_layer())
                .init();
        }
        _ => {
            tracing_subscriber::registry()
                .with(env_filter)
                .with(tracing_subscriber::fmt::layer())
                .with(sentry_layer())
                .init();
        }
    }

    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".to_string());
    let addr = format!("0.0.0.0:{port}");

    let state = AppState {
        client: Client::new(),
        base_url: SPANISHDICT_BASE_URL.to_string(),
        suggest_url: SUGGEST_BASE_URL.to_string(),
    };

    let app = build_router(state);

    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    tracing::info!("listening on {addr}");
    axum::serve(listener, app).await.unwrap();
}
