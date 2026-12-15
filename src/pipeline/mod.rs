use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

use crate::collector::ActivitySample;
use crate::error::StorageError;
use crate::rules::{evaluate_privacy, PrivacyOutcome};
use crate::storage::{NewSpan, Storage};

/// Live runtime status reported by `/api/v1/status` and `time status`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DaemonRuntimeStatus {
    pub tracking: bool,
    pub is_afk: bool,
    pub is_screen_locked: bool,
    pub accessibility_granted: bool,
    pub last_sample_ts: Option<i64>,
    pub current_app_name: Option<String>,
}

/// Shared thread-safe handle to the daemon's runtime status.
pub type SharedDaemonStatus = Arc<RwLock<DaemonRuntimeStatus>>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenSpan {
    id: i64,
    end_ts: i64,
    bundle_id: Option<String>,
    app_name: String,
    window_title: Option<String>,
    is_afk: bool,
}

impl OpenSpan {
    fn matches(&self, sample: &ActivitySample, is_afk: bool) -> bool {
        self.is_afk == is_afk
            && self.bundle_id == sample.bundle_id
            && self.app_name == sample.app_name
            && self.window_title == sample.window_title
    }
}

/// Canonical outcome of processing one activity sample through the pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleOutcome {
    pub is_afk: bool,
    pub is_screen_locked: bool,
    pub timestamp: i64,
    pub app_name: String,
    pub ignored: bool,
}

/// Processes raw platform samples through privacy filtering, AFK detection, and interval merging.
pub struct ActivityPipeline {
    storage: Storage,
    idle_threshold_secs: u64,
    max_merge_gap_secs: i64,
    open_span: Option<OpenSpan>,
}

impl ActivityPipeline {
    /// Creates a new `ActivityPipeline`.
    pub fn new(storage: Storage, idle_threshold_secs: u64, max_merge_gap_secs: i64) -> Self {
        Self {
            storage,
            idle_threshold_secs,
            max_merge_gap_secs,
            open_span: None,
        }
    }

    /// Processes one sample, applying privacy rules before persistence and merging identical spans.
    pub fn process_sample(
        &mut self,
        mut sample: ActivitySample,
    ) -> Result<SampleOutcome, StorageError> {
        let is_afk = sample.is_screen_locked || sample.idle_secs >= self.idle_threshold_secs as f64;
        let is_screen_locked = sample.is_screen_locked;
        let timestamp = sample.timestamp;

        if is_afk {
            sample.bundle_id = None;
            sample.app_name = if sample.is_screen_locked {
                "Screen Locked".to_string()
            } else {
                "Idle".to_string()
            };
            sample.window_title = None;
        } else {
            let privacy_rules = self.storage.list_privacy_rules()?;
            match evaluate_privacy(&mut sample, &privacy_rules) {
                PrivacyOutcome::Ignore => {
                    // Close any open span up to this boundary if within merge gap, then skip persistence.
                    if let Some(open) = self.open_span.take() {
                        let gap = sample.timestamp - open.end_ts;
                        if gap > 0 && gap <= self.max_merge_gap_secs {
                            self.storage.extend_span(open.id, sample.timestamp)?;
                        }
                    }
                    return Ok(SampleOutcome {
                        is_afk: false,
                        is_screen_locked,
                        timestamp,
                        app_name: sample.app_name,
                        ignored: true,
                    });
                }
                PrivacyOutcome::RedactedTitle | PrivacyOutcome::Keep => {}
            }
        }

        let outcome = SampleOutcome {
            is_afk,
            is_screen_locked,
            timestamp,
            app_name: sample.app_name.clone(),
            ignored: false,
        };

        if let Some(open) = self.open_span.as_mut() {
            let gap = sample.timestamp - open.end_ts;
            if gap >= 0 && gap <= self.max_merge_gap_secs {
                if open.matches(&sample, is_afk) {
                    if sample.timestamp > open.end_ts {
                        self.storage.extend_span(open.id, sample.timestamp)?;
                        open.end_ts = sample.timestamp;
                    }
                    return Ok(outcome);
                } else if sample.timestamp > open.end_ts {
                    // Close the previous span cleanly at the transition timestamp.
                    self.storage.extend_span(open.id, sample.timestamp)?;
                }
            }
        }

        let id = self.storage.insert_span(&NewSpan {
            start_ts: sample.timestamp,
            end_ts: sample.timestamp,
            bundle_id: sample.bundle_id.as_deref(),
            app_name: &sample.app_name,
            window_title: sample.window_title.as_deref(),
            domain: None,
            is_afk,
        })?;

        self.open_span = Some(OpenSpan {
            id,
            end_ts: sample.timestamp,
            bundle_id: sample.bundle_id,
            app_name: sample.app_name,
            window_title: sample.window_title,
            is_afk,
        });

        Ok(outcome)
    }

    /// Flushes/closes the active in-memory span on shutdown.
    pub fn flush(&mut self) {
        self.open_span = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{MatchField, MatchType, NewPrivacyRule, PrivacyAction};
    use crate::storage::SpanQuery;

    fn mk_sample(
        ts: i64,
        app: &str,
        title: Option<&str>,
        idle_secs: f64,
        locked: bool,
    ) -> ActivitySample {
        ActivitySample {
            timestamp: ts,
            bundle_id: Some(format!("com.example.{app}")),
            app_name: app.to_string(),
            window_title: title.map(str::to_string),
            idle_secs,
            is_screen_locked: locked,
        }
    }

    #[test]
    fn merges_identical_consecutive_samples_and_splits_on_sleep_gap() {
        let storage = Storage::open_in_memory().expect("db");
        let mut pipeline = ActivityPipeline::new(storage.clone(), 120, 30);

        pipeline
            .process_sample(mk_sample(1000, "Code", Some("main.rs"), 0.0, false))
            .expect("s1");
        pipeline
            .process_sample(mk_sample(1005, "Code", Some("main.rs"), 0.0, false))
            .expect("s2");
        pipeline
            .process_sample(mk_sample(1010, "Code", Some("main.rs"), 0.0, false))
            .expect("s3");

        // Switch app at 1015 -> extends first span to 1015 and starts new span at 1015
        pipeline
            .process_sample(mk_sample(1015, "Terminal", Some("zsh"), 0.0, false))
            .expect("s4");

        // Large sleep gap (> 30s) -> does not extend Terminal span past 1015
        pipeline
            .process_sample(mk_sample(1200, "Terminal", Some("zsh"), 0.0, false))
            .expect("s5");

        let spans = storage
            .query_spans(&SpanQuery {
                include_afk: true,
                ..Default::default()
            })
            .expect("query");

        assert_eq!(spans.len(), 3);
        assert_eq!(
            (
                spans[0].app_name.as_str(),
                spans[0].start_ts,
                spans[0].end_ts
            ),
            ("Code", 1000, 1015)
        );
        assert_eq!(
            (
                spans[1].app_name.as_str(),
                spans[1].start_ts,
                spans[1].end_ts
            ),
            ("Terminal", 1015, 1015)
        );
        assert_eq!(
            (
                spans[2].app_name.as_str(),
                spans[2].start_ts,
                spans[2].end_ts
            ),
            ("Terminal", 1200, 1200)
        );
    }

    #[test]
    fn privacy_rules_apply_before_persistence_and_afk_is_marked() {
        let storage = Storage::open_in_memory().expect("db");
        storage
            .create_privacy_rule(&NewPrivacyRule {
                action: PrivacyAction::Ignore,
                match_field: MatchField::WindowTitle,
                match_type: MatchType::Contains,
                pattern: "SecretProject".to_string(),
            })
            .expect("rule");

        let mut pipeline = ActivityPipeline::new(storage.clone(), 120, 30);

        let o1 = pipeline
            .process_sample(mk_sample(100, "Safari", Some("SecretProject"), 0.0, false))
            .expect("ignored");
        assert!(o1.ignored);
        assert!(!o1.is_afk);

        let o2 = pipeline
            .process_sample(mk_sample(
                105,
                "1Password",
                Some("Personal Vault"),
                0.0,
                false,
            ))
            .expect("redacted");
        assert!(!o2.ignored);
        assert!(!o2.is_afk);
        assert_eq!(o2.app_name, "1Password");

        let o3 = pipeline
            .process_sample(mk_sample(110, "Code", Some("lib.rs"), 150.0, false))
            .expect("afk");
        assert!(o3.is_afk);
        assert_eq!(o3.app_name, "Idle");

        let all_spans = storage
            .query_spans(&SpanQuery {
                include_afk: true,
                ..Default::default()
            })
            .expect("query");

        assert_eq!(all_spans.len(), 2);
        assert_eq!(all_spans[0].app_name, "1Password");
        assert_eq!(all_spans[0].window_title, None);
        assert!(!all_spans[0].is_afk);

        assert_eq!(all_spans[1].app_name, "Idle");
        assert!(all_spans[1].is_afk);
    }
}
