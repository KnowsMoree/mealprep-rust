use std::sync::Arc;
use std::time::Duration;

use axum::http::{HeaderName, StatusCode};
use common_config::AppConfig;
use common_telemetry::init_tracing;
use mealprep::api::{AppState, router};
use mealprep::cache::CacheBackend;
use mealprep::repositories::sqlx::SqlxRepositories;
use mealprep::service::MealPrepService;
use sqlx::postgres::PgPoolOptions;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Load .env when present; real environment variables still win.
    let _ = dotenvy::dotenv();
    let config = Arc::new(AppConfig::from_env()?);
    init_tracing(&config.log_filter, config.log_json);

    let pool = PgPoolOptions::new()
        .max_connections(config.database_max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .idle_timeout(Duration::from_secs(60))
        .max_lifetime(Duration::from_secs(30 * 60))
        .connect(&config.database_url)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;

    let cache = Arc::new(CacheBackend::from_url(&config.redis_url).await);
    let repo = Arc::new(SqlxRepositories::new(pool.clone()));
    let service = Arc::new(MealPrepService::new(repo, cache, config.clone()));

    let request_id = HeaderName::from_static("x-request-id");
    let app = router(AppState::new(service, pool))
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

    // Bound only the shutdown drain: the server runs until ctrl_c, then we give
    // in-flight requests at most SHUTDOWN_TIMEOUT_SECS to finish.
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        let _ = shutdown_rx.await;
    });
    let server = tokio::spawn(server.into_future());

    shutdown_signal().await;
    let _ = shutdown_tx.send(());
    match tokio::time::timeout(Duration::from_secs(config.shutdown_timeout_secs), server).await {
        Ok(Ok(Ok(()))) => tracing::info!("shutdown complete"),
        Ok(Ok(Err(error))) => tracing::error!(%error, "server error"),
        Ok(Err(error)) => tracing::error!(%error, "server task failed"),
        Err(_) => tracing::warn!("graceful shutdown timed out; exiting"),
    }
    Ok(())
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("install SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
