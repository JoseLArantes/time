use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use thiserror::Error;

/// Errors arising from loading, creating, or securing configuration and token files.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("could not determine user home directory")]
    MissingHomeDir,

    #[error("I/O error for {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse configuration TOML: {0}")]
    ParseToml(#[from] toml::de::Error),

    #[error("failed to serialize configuration TOML: {0}")]
    SerializeToml(#[from] toml::ser::Error),

    #[error("invalid configuration: {0}")]
    Invalid(String),
}

/// Errors arising from platform activity collection.
#[derive(Debug, Error)]
pub enum CollectorError {
    #[error("platform collector unavailable: {0}")]
    Unavailable(String),

    #[error("OS API failure: {0}")]
    PlatformFailure(String),
}

/// Errors arising from rule parsing and validation.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum RuleError {
    #[error("{0}")]
    Invalid(String),
}

/// Errors arising from SQLite storage operations.
#[derive(Debug, Error)]
pub enum StorageError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("storage mutex lock poisoned")]
    LockPoisoned,

    #[error("resource not found: {0}")]
    NotFound(String),

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("configuration/file permission error: {0}")]
    Config(#[from] ConfigError),
}

impl From<RuleError> for StorageError {
    fn from(err: RuleError) -> Self {
        StorageError::InvalidInput(err.to_string())
    }
}

/// Errors returned by HTTP API handlers.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("unauthorized")]
    Unauthorized,

    #[error("bad request: {0}")]
    BadRequest(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("internal error: {0}")]
    Internal(String),
}

impl From<StorageError> for ApiError {
    fn from(err: StorageError) -> Self {
        match err {
            StorageError::NotFound(msg) => ApiError::NotFound(msg),
            StorageError::InvalidInput(msg) => ApiError::BadRequest(msg),
            StorageError::Conflict(msg) => ApiError::Conflict(msg),
            StorageError::Sqlite(rusqlite::Error::SqliteFailure(sqlite_err, _))
                if sqlite_err.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                ApiError::Conflict("constraint violation".to_string())
            }
            other => ApiError::Internal(other.to_string()),
        }
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self {
            ApiError::Unauthorized => StatusCode::UNAUTHORIZED,
            ApiError::BadRequest(_) => StatusCode::BAD_REQUEST,
            ApiError::NotFound(_) => StatusCode::NOT_FOUND,
            ApiError::Conflict(_) => StatusCode::CONFLICT,
            ApiError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let body = Json(ErrorBody {
            error: self.to_string(),
        });
        (status, body).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[test]
    fn rule_error_becomes_invalid_storage_input() {
        let converted = StorageError::from(RuleError::Invalid("bad rule".to_string()));
        assert!(matches!(converted, StorageError::InvalidInput(msg) if msg == "bad rule"));
    }

    #[test]
    fn storage_errors_map_to_api_errors() {
        let cases = [
            StorageError::NotFound("x".to_string()),
            StorageError::InvalidInput("y".to_string()),
            StorageError::Conflict("z".to_string()),
            StorageError::LockPoisoned,
            StorageError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE),
                None,
            )),
            StorageError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(1),
                None,
            )),
        ];
        let mapped: Vec<ApiError> = cases.into_iter().map(ApiError::from).collect();
        assert!(matches!(&mapped[0], ApiError::NotFound(msg) if msg == "x"));
        assert!(matches!(&mapped[1], ApiError::BadRequest(msg) if msg == "y"));
        assert!(matches!(&mapped[2], ApiError::Conflict(msg) if msg == "z"));
        assert!(matches!(&mapped[3], ApiError::Internal(_)));
        assert!(matches!(&mapped[4], ApiError::Conflict(msg) if msg == "constraint violation"));
        assert!(matches!(&mapped[5], ApiError::Internal(_)));
    }

    #[tokio::test]
    async fn api_error_responses_use_the_matching_http_status() {
        let cases = [
            (ApiError::Unauthorized, StatusCode::UNAUTHORIZED),
            (
                ApiError::BadRequest("bad".to_string()),
                StatusCode::BAD_REQUEST,
            ),
            (
                ApiError::NotFound("missing".to_string()),
                StatusCode::NOT_FOUND,
            ),
            (
                ApiError::Conflict("conflict".to_string()),
                StatusCode::CONFLICT,
            ),
            (
                ApiError::Internal("boom".to_string()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
        ];

        for (err, expected_status) in cases {
            let response = err.into_response();
            assert_eq!(response.status(), expected_status);
            let bytes = response
                .into_body()
                .collect()
                .await
                .expect("collect")
                .to_bytes();
            let value: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
            let message = value["error"].as_str().expect("error string");
            assert!(!message.is_empty());
        }
    }
}
