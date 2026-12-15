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
    fn display_messages_cover_structured_errors() {
        assert_eq!(
            ConfigError::MissingHomeDir.to_string(),
            "could not determine user home directory"
        );
        assert_eq!(
            ConfigError::Invalid("bad".to_string()).to_string(),
            "invalid configuration: bad"
        );
        assert_eq!(
            CollectorError::Unavailable("none".to_string()).to_string(),
            "platform collector unavailable: none"
        );
        assert_eq!(
            CollectorError::PlatformFailure("broken".to_string()).to_string(),
            "OS API failure: broken"
        );
        assert_eq!(RuleError::Invalid("nope".to_string()).to_string(), "nope");
        assert_eq!(
            StorageError::NotFound("span 1".to_string()).to_string(),
            "resource not found: span 1"
        );
        assert_eq!(
            StorageError::LockPoisoned.to_string(),
            "storage mutex lock poisoned"
        );
        assert_eq!(
            StorageError::InvalidInput("bad".to_string()).to_string(),
            "invalid input: bad"
        );
        assert_eq!(
            StorageError::Conflict("dup".to_string()).to_string(),
            "conflict: dup"
        );
    }

    #[test]
    fn rule_error_converts_to_storage_invalid_input() {
        let converted: StorageError = RuleError::Invalid("bad rule".to_string()).into();
        match converted {
            StorageError::InvalidInput(msg) => assert_eq!(msg, "bad rule"),
            other => panic!("unexpected variant: {other:?}"),
        }
    }

    #[test]
    fn storage_errors_map_to_api_errors() {
        assert!(matches!(
            ApiError::from(StorageError::NotFound("x".to_string())),
            ApiError::NotFound(msg) if msg == "x"
        ));
        assert!(matches!(
            ApiError::from(StorageError::InvalidInput("y".to_string())),
            ApiError::BadRequest(msg) if msg == "y"
        ));
        assert!(matches!(
            ApiError::from(StorageError::Conflict("z".to_string())),
            ApiError::Conflict(msg) if msg == "z"
        ));
        assert!(matches!(
            ApiError::from(StorageError::LockPoisoned),
            ApiError::Internal(_)
        ));

        let constraint = rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE),
            None,
        );
        assert!(matches!(
            ApiError::from(StorageError::Sqlite(constraint)),
            ApiError::Conflict(msg) if msg == "constraint violation"
        ));

        let other_sqlite = rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(1), None);
        assert!(matches!(
            ApiError::from(StorageError::Sqlite(other_sqlite)),
            ApiError::Internal(_)
        ));
    }

    #[tokio::test]
    async fn api_error_responses_map_status_codes_and_json_bodies() {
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
            let expected_body = err.to_string();
            let response = err.into_response();
            assert_eq!(response.status(), expected_status);
            let bytes = response
                .into_body()
                .collect()
                .await
                .expect("collect")
                .to_bytes();
            let value: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
            assert_eq!(value["error"], expected_body);
        }
    }
}
