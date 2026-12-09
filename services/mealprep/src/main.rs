use std::time::Duration;

use axum::Router;
use axum::http::{HeaderName, StatusCode};
use common_config::AppConfig;
use common_telemetry::init_tracing;
use mealprep::api::health::health_router;
use sqlx::postgres::PgPoolOptions;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = AppConfig::from_env()?;
    init_tracing(&config.log_filter, config.log_json);

    let pool = PgPoolOptions::new()
        .max_connections(config.database_max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .idle_timeout(Duration::from_secs(60))
        .max_lifetime(Duration::from_secs(30 * 60))
        .connect(&config.database_url)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;

    let request_id = HeaderName::from_static("x-request-id");
    let app = Router::new()
        .merge(health_router(pool.clone()))
        .layer(PropagateRequestIdLayer::new(request_id.clone()))
        .layer(TraceLayer::new_for_http())
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_millis(config.request_timeout_ms),
        ))
        .layer(RequestBodyLimitLayer::new(1024 * 1024))
        .layer(SetRequestIdLayer::new(request_id, MakeRequestUuid));

    let listener =
        tokio::net::TcpListener::bind((config.http_host.as_str(), config.http_port)).await?;
    tracing::info!(port = config.http_port, "mealprep listening");

    let server = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal());
    if tokio::time::timeout(Duration::from_secs(config.shutdown_timeout_secs), server)
        .await
        .is_err()
    {
        tracing::warn!("graceful shutdown timed out; exiting");
    }
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
