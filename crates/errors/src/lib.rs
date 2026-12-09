//! One error type for the whole service: handlers return [`AppError`] and the
//! HTTP mapping lives in a single place.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

/// Convenient result alias used by handlers and services.
pub type Result<T> = std::result::Result<T, AppError>;

/// An error carrying the HTTP status, a stable machine-readable code and a
/// human-readable message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl AppError {
    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code,
            message: message.into(),
        }
    }

    pub fn not_found(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            code,
            message: message.into(),
        }
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::CONFLICT,
            code,
            message: message.into(),
        }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "INTERNAL",
            message: message.into(),
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let body = Json(json!({
            "error": { "code": self.code, "message": self.message }
        }));
        (self.status, body).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_constructors_map_to_status_and_code() {
        let e = AppError::not_found("PREP_NOT_FOUND", "missing");
        assert_eq!(e.status, StatusCode::NOT_FOUND);
        assert_eq!(e.code, "PREP_NOT_FOUND");
        assert_eq!(e.message, "missing");
        assert_eq!(
            AppError::bad_request("INVALID_BUDGET", "negative").status,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            AppError::conflict("ALREADY_SUBMITTED", "done").status,
            StatusCode::CONFLICT
        );
        assert_eq!(
            AppError::internal("boom").status,
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }
}
