use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use common_errors::{AppError, Result};
use serde_json::{Value, json};
use sqlx::PgPool;

/// Liveness: the process is up. No dependencies are touched.
pub async fn live() -> (StatusCode, &'static str) {
    (StatusCode::OK, "ok")
}

/// Readiness: the database answers a trivial query.
pub async fn ready(State(pool): State<PgPool>) -> Result<Json<Value>> {
    sqlx::query("SELECT 1")
        .fetch_one(&pool)
        .await
        .map_err(|e| AppError::internal(format!("database not ready: {e}")))?;
    Ok(Json(json!({ "status": "ready" })))
}

/// The two health routes with their full paths, ready to merge into a router.
pub fn health_router(pool: PgPool) -> Router {
    Router::new()
        .route("/health/live", get(live))
        .route("/health/ready", get(ready))
        .with_state(pool)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    #[tokio::test]
    async fn live_route_returns_ok() {
        let app = axum::Router::new().route("/health/live", axum::routing::get(live));
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/health/live")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }
}
