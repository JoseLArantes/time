use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::merge::TimelineEntry;

#[derive(Debug)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.status == 0 {
            write!(f, "{}", self.message)
        } else {
            write!(f, "HTTP {}: {}", self.status, self.message)
        }
    }
}

impl std::error::Error for ApiError {}

#[derive(Debug, Clone, Deserialize)]
pub struct Health {
    pub status: String,
    pub version: String,
    pub schema_version: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DaemonStatus {
    pub tracking: bool,
    pub is_afk: bool,
    pub is_screen_locked: bool,
    pub accessibility_granted: bool,
    pub last_sample_ts: Option<i64>,
    pub current_app_name: Option<String>,
    pub uptime_secs: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CategorySummary {
    pub category_id: Option<i64>,
    pub category_name: String,
    pub productivity_score: i32,
    pub duration_secs: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Summary {
    pub total_active_secs: i64,
    pub total_afk_secs: i64,
    pub productivity_pulse: f64,
    pub by_category: Vec<CategorySummary>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub productivity_score: i32,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NewCategory {
    pub name: String,
    pub productivity_score: i32,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CategorizationRule {
    pub id: i64,
    pub category_id: i64,
    pub priority: i32,
    pub match_field: String,
    pub match_type: String,
    pub pattern: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PrivacyRule {
    pub id: i64,
    pub action: String,
    pub match_field: String,
    pub match_type: String,
    pub pattern: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rules {
    pub categorization_rules: Vec<CategorizationRule>,
    pub privacy_rules: Vec<PrivacyRule>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ManualEntry {
    pub id: i64,
    pub description: String,
    pub category_id: Option<i64>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
    pub start_ts: i64,
    pub end_ts: Option<i64>,
    pub duration_secs: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TimerList {
    pub active: Option<ManualEntry>,
    pub entries: Vec<ManualEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StoppedTimer {
    pub stopped: Option<ManualEntry>,
}

pub struct Client {
    base: String,
    token: Option<String>,
    agent: ureq::Agent,
}

impl Client {
    pub fn new(base: impl Into<String>, token: Option<String>) -> Self {
        Self::with_timeout(base, token, std::time::Duration::from_secs(8))
    }

    pub fn with_timeout(
        base: impl Into<String>,
        token: Option<String>,
        timeout: std::time::Duration,
    ) -> Self {
        let agent = ureq::AgentBuilder::new().timeout(timeout).build();
        Self {
            base: base.into().trim_end_matches('/').to_string(),
            token,
            agent,
        }
    }

    pub fn health(&self) -> Result<Health, ApiError> {
        self.send("GET", "/api/v1/health", None, false)
    }

    pub fn status(&self) -> Result<DaemonStatus, ApiError> {
        self.send("GET", "/api/v1/status", None, true)
    }

    pub fn summary(&self, from: i64, to: i64) -> Result<Summary, ApiError> {
        self.send(
            "GET",
            &format!("/api/v1/summary?from={from}&to={to}"),
            None,
            true,
        )
    }

    pub fn timeline(
        &self,
        from: i64,
        to: i64,
        include_afk: bool,
    ) -> Result<Vec<TimelineEntry>, ApiError> {
        self.send(
            "GET",
            &format!("/api/v1/timeline?from={from}&to={to}&include_afk={include_afk}&limit=500"),
            None,
            true,
        )
    }

    pub fn categories(&self) -> Result<Vec<Category>, ApiError> {
        self.send("GET", "/api/v1/categories", None, true)
    }

    pub fn create_category(&self, body: &NewCategory) -> Result<Category, ApiError> {
        self.send("POST", "/api/v1/categories", Some(&json_body(body)?), true)
    }

    pub fn update_category(&self, id: i64, body: &NewCategory) -> Result<Category, ApiError> {
        self.send(
            "PUT",
            &format!("/api/v1/categories/{id}"),
            Some(&json_body(body)?),
            true,
        )
    }

    pub fn delete_category(&self, id: i64) -> Result<(), ApiError> {
        self.send_empty("DELETE", &format!("/api/v1/categories/{id}"))
    }

    pub fn rules(&self) -> Result<Rules, ApiError> {
        self.send("GET", "/api/v1/rules", None, true)
    }

    pub fn create_rule(&self, body: &Value) -> Result<Value, ApiError> {
        self.send("POST", "/api/v1/rules", Some(body), true)
    }

    pub fn update_rule(&self, id: i64, body: &Value) -> Result<Value, ApiError> {
        self.send("PUT", &format!("/api/v1/rules/{id}"), Some(body), true)
    }

    pub fn delete_rule(&self, id: i64, kind: &str) -> Result<(), ApiError> {
        self.send_empty("DELETE", &format!("/api/v1/rules/{id}?kind={kind}"))
    }

    pub fn timer(&self) -> Result<TimerList, ApiError> {
        self.send("GET", "/api/v1/timer", None, true)
    }

    pub fn start_timer(
        &self,
        description: &str,
        category_id: Option<i64>,
    ) -> Result<ManualEntry, ApiError> {
        let body = serde_json::json!({
            "description": description,
            "category_id": category_id,
        });
        self.send("POST", "/api/v1/timer/start", Some(&body), true)
    }

    pub fn stop_timer(&self) -> Result<StoppedTimer, ApiError> {
        self.send("POST", "/api/v1/timer/stop", None, true)
    }

    pub fn delete_entry(&self, id: i64) -> Result<(), ApiError> {
        self.send_empty("DELETE", &format!("/api/v1/timer/entries/{id}"))
    }

    pub fn update_entry(&self, id: i64, body: &Value) -> Result<ManualEntry, ApiError> {
        self.send(
            "PUT",
            &format!("/api/v1/timer/entries/{id}"),
            Some(body),
            true,
        )
    }

    fn send<T: DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        auth: bool,
    ) -> Result<T, ApiError> {
        let response = self.call(method, path, body, auth)?;
        response.into_json().map_err(|err| ApiError {
            status: 0,
            message: err.to_string(),
        })
    }

    fn send_empty(&self, method: &str, path: &str) -> Result<(), ApiError> {
        let _ = self.call(method, path, None, true)?;
        Ok(())
    }

    fn call(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        auth: bool,
    ) -> Result<ureq::Response, ApiError> {
        let url = format!("{}{path}", self.base);
        let mut request = self.agent.request(method, &url);
        if auth {
            let token = self.token.as_deref().ok_or_else(|| ApiError {
                status: 0,
                message: "missing API token".into(),
            })?;
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        let result = if let Some(body) = body {
            request.send_json(body)
        } else {
            request.call()
        };
        match result {
            Ok(response) => Ok(response),
            Err(ureq::Error::Status(code, response)) => {
                let message = response.into_string().unwrap_or_default();
                Err(ApiError {
                    status: code,
                    message,
                })
            }
            Err(ureq::Error::Transport(err)) => Err(ApiError {
                status: 0,
                message: err.to_string(),
            }),
        }
    }
}

fn json_body(body: &impl Serialize) -> Result<Value, ApiError> {
    serde_json::to_value(body).map_err(|err| ApiError {
        status: 0,
        message: err.to_string(),
    })
}
