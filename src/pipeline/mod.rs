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

    #[test]
    fn locked_and_idle_samples_are_normalized_without_private_fields() {
        let storage = Storage::open_in_memory().expect("db");
        let mut pipeline = ActivityPipeline::new(storage.clone(), 120, 30);

        let locked = pipeline
            .process_sample(mk_sample(100, "Code", Some("Secret"), 0.0, true))
            .expect("locked");
        assert!(locked.is_afk);
        assert!(locked.is_screen_locked);
        assert_eq!(locked.app_name, "Screen Locked");

        let idle_boundary = pipeline
            .process_sample(mk_sample(130, "Code", Some("main.rs"), 120.0, false))
            .expect("idle boundary");
        assert!(idle_boundary.is_afk);
        assert!(!idle_boundary.is_screen_locked);
        assert_eq!(idle_boundary.app_name, "Idle");

        let spans = storage
            .query_spans(&SpanQuery {
                include_afk: true,
                ..Default::default()
            })
            .expect("query");
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].app_name, "Screen Locked");
        assert_eq!(spans[0].bundle_id, None);
        assert_eq!(spans[0].window_title, None);
        assert!(spans[0].is_afk);
        assert_eq!(spans[1].app_name, "Idle");
        assert_eq!(spans[1].bundle_id, None);
        assert_eq!(spans[1].window_title, None);
    }

    #[test]
    fn redact_privacy_rule_persists_span_without_window_title() {
        let storage = Storage::open_in_memory().expect("db");
        storage
            .create_privacy_rule(&NewPrivacyRule {
                action: PrivacyAction::RedactTitle,
                match_field: MatchField::AppName,
                match_type: MatchType::Contains,
                pattern: "vault".to_string(),
            })
            .expect("rule");
        let mut pipeline = ActivityPipeline::new(storage.clone(), 120, 30);

        let outcome = pipeline
            .process_sample(mk_sample(500, "Vault", Some("Bank Account"), 0.0, false))
            .expect("redacted");
        assert!(!outcome.ignored);
        assert!(!outcome.is_afk);

        let spans = storage
            .query_spans(&SpanQuery {
                include_afk: true,
                ..Default::default()
            })
            .expect("query");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].app_name, "Vault");
        assert_eq!(spans[0].window_title, None);
    }

    #[test]
    fn ignored_sample_closes_open_span_only_within_merge_gap() {
        let storage = Storage::open_in_memory().expect("db");
        storage
            .create_privacy_rule(&NewPrivacyRule {
                action: PrivacyAction::Ignore,
                match_field: MatchField::WindowTitle,
                match_type: MatchType::Contains,
                pattern: "Secret".to_string(),
            })
            .expect("rule");

        let mut pipeline = ActivityPipeline::new(storage.clone(), 120, 30);
        pipeline
            .process_sample(mk_sample(1000, "Code", Some("main.rs"), 0.0, false))
            .expect("first");
        let ignored = pipeline
            .process_sample(mk_sample(1010, "Code", Some("Secret notes"), 0.0, false))
            .expect("ignored within gap");
        assert!(ignored.ignored);

        // After ignore closed the open span, the next sample starts a new span.
        pipeline
            .process_sample(mk_sample(1015, "Code", Some("main.rs"), 0.0, false))
            .expect("after ignore");

        let spans = storage
            .query_spans(&SpanQuery {
                include_afk: true,
                ..Default::default()
            })
            .expect("query");
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].start_ts, 1000);
        assert_eq!(spans[0].end_ts, 1010);
        assert_eq!(spans[1].start_ts, 1015);
        assert_eq!(spans[1].end_ts, 1015);

        // An ignored sample after a large gap does not extend the stale open span.
        let mut second = ActivityPipeline::new(storage.clone(), 120, 30);
        second
            .process_sample(mk_sample(2000, "Terminal", Some("zsh"), 0.0, false))
            .expect("open");
        let ignored_far = second
            .process_sample(mk_sample(2100, "Terminal", Some("Secret docs"), 0.0, false))
            .expect("ignored across gap");
        assert!(ignored_far.ignored);

        let spans = storage
            .query_spans(&SpanQuery {
                include_afk: true,
                ..Default::default()
            })
            .expect("query");
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[2].start_ts, 2000);
        assert_eq!(spans[2].end_ts, 2000);
    }

    #[test]
    fn splits_spans_on_title_or_bundle_changes_and_merges_zero_gap_samples() {
        let storage = Storage::open_in_memory().expect("db");
        let mut pipeline = ActivityPipeline::new(storage.clone(), 120, 30);

        pipeline
            .process_sample(mk_sample(100, "Code", Some("main.rs"), 0.0, false))
            .expect("first");
        // Exact same timestamp and identity: no extension but no duplicate span.
        pipeline
            .process_sample(mk_sample(100, "Code", Some("main.rs"), 0.0, false))
            .expect("dup ts");
        // Same timestamp but different title inserts a new span without extending the old one.
        pipeline
            .process_sample(mk_sample(100, "Code", Some("lib.rs"), 0.0, false))
            .expect("new title");
        // Same app/title but different bundle id splits after extending the previous span.
        let mut different_bundle = mk_sample(110, "Code", Some("lib.rs"), 0.0, false);
        different_bundle.bundle_id = Some("com.example.Other".to_string());
        pipeline
            .process_sample(different_bundle)
            .expect("new bundle");

        let spans = storage
            .query_spans(&SpanQuery {
                include_afk: true,
                ..Default::default()
            })
            .expect("query");
        assert_eq!(spans.len(), 3);
        assert_eq!((spans[0].start_ts, spans[0].end_ts), (100, 100));
        assert_eq!((spans[1].start_ts, spans[1].end_ts), (100, 110));
        assert_eq!((spans[2].start_ts, spans[2].end_ts), (110, 110));
        assert_eq!(spans[2].bundle_id.as_deref(), Some("com.example.Other"));
    }

    #[test]
    fn out_of_order_timestamp_and_flush_start_new_spans() {
        let storage = Storage::open_in_memory().expect("db");
        let mut pipeline = ActivityPipeline::new(storage.clone(), 120, 30);

        pipeline
            .process_sample(mk_sample(500, "Code", Some("main.rs"), 0.0, false))
            .expect("first");
        // Timestamp earlier than the open span end is not merged.
        pipeline
            .process_sample(mk_sample(400, "Code", Some("main.rs"), 0.0, false))
            .expect("earlier");
        pipeline.flush();
        pipeline
            .process_sample(mk_sample(505, "Code", Some("main.rs"), 0.0, false))
            .expect("after flush");

        let spans = storage
            .query_spans(&SpanQuery {
                include_afk: true,
                ..Default::default()
            })
            .expect("query");
        assert_eq!(spans.len(), 3);
        assert_eq!((spans[0].start_ts, spans[0].end_ts), (400, 400));
        assert_eq!((spans[1].start_ts, spans[1].end_ts), (500, 500));
        assert_eq!((spans[2].start_ts, spans[2].end_ts), (505, 505));
    }
}
