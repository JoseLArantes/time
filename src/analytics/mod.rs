use std::collections::HashMap;

use regex::Regex;
use serde::Serialize;

use crate::error::StorageError;
use crate::rules::{CategorizationRule, Category, MatchField, MatchType, ResolvedCategory};
use crate::storage::{ActivitySpan, SpanQuery, Storage};

enum CompiledMatcher {
    Exact(String),
    ContainsLower(String),
    Regex(Option<Regex>),
}

impl CompiledMatcher {
    fn from_rule(match_type: &MatchType, pattern: &str) -> Self {
        match match_type {
            MatchType::Exact => Self::Exact(pattern.to_string()),
            MatchType::Contains => Self::ContainsLower(pattern.to_lowercase()),
            MatchType::Regex => Self::Regex(Regex::new(pattern).ok()),
        }
    }

    fn is_match(&self, value: &str) -> bool {
        match self {
            Self::Exact(pattern) => value.eq_ignore_ascii_case(pattern),
            Self::ContainsLower(lower) => value.to_lowercase().contains(lower),
            Self::Regex(Some(re)) => re.is_match(value),
            Self::Regex(None) => false,
        }
    }
}

struct CompiledRule {
    category_id: i64,
    match_field: MatchField,
    matcher: CompiledMatcher,
}

/// Pre-compiled, priority-ordered categorization rule evaluator.
pub struct CompiledRuleSet {
    rules: Vec<CompiledRule>,
    categories_by_id: HashMap<i64, Category>,
    uncategorized: ResolvedCategory,
}

impl CompiledRuleSet {
    /// Builds a compiled rule set, sorting rules once (`priority DESC, id ASC`)
    /// and pre-compiling regex/contains matchers.
    pub fn new(rules: &[CategorizationRule], categories: &[Category]) -> Self {
        let mut ordered: Vec<&CategorizationRule> = rules.iter().collect();
        ordered.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));

        let compiled_rules = ordered
            .into_iter()
            .map(|rule| CompiledRule {
                category_id: rule.category_id,
                match_field: rule.match_field.clone(),
                matcher: CompiledMatcher::from_rule(&rule.match_type, &rule.pattern),
            })
            .collect();

        let categories_by_id: HashMap<i64, Category> =
            categories.iter().map(|c| (c.id, c.clone())).collect();

        let uncategorized = categories
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case("Uncategorized"))
            .map(|c| ResolvedCategory {
                category_id: Some(c.id),
                category_name: c.name.clone(),
                productivity_score: c.productivity_score,
            })
            .unwrap_or_else(|| ResolvedCategory {
                category_id: None,
                category_name: "Uncategorized".to_string(),
                productivity_score: 0,
            });

        Self {
            rules: compiled_rules,
            categories_by_id,
            uncategorized,
        }
    }

    /// Resolves a span's category using the pre-compiled rule set.
    pub fn categorize(
        &self,
        bundle_id: Option<&str>,
        app_name: &str,
        window_title: Option<&str>,
        domain: Option<&str>,
    ) -> ResolvedCategory {
        for rule in &self.rules {
            let val = match rule.match_field {
                MatchField::BundleId => bundle_id,
                MatchField::AppName => Some(app_name),
                MatchField::WindowTitle => window_title,
                MatchField::Domain => domain,
            };
            let Some(val) = val else {
                continue;
            };

            if rule.matcher.is_match(val) {
                if let Some(cat) = self.categories_by_id.get(&rule.category_id) {
                    return ResolvedCategory {
                        category_id: Some(cat.id),
                        category_name: cat.name.clone(),
                        productivity_score: cat.productivity_score,
                    };
                }
            }
        }

        self.uncategorized.clone()
    }
}

/// Aggregated duration for a single category.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CategorySummary {
    pub category_id: Option<i64>,
    pub category_name: String,
    pub productivity_score: i32,
    pub duration_secs: i64,
}

/// Aggregated duration for a single application.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AppSummary {
    pub app_name: String,
    pub bundle_id: Option<String>,
    pub duration_secs: i64,
}

/// Aggregated activity summary and productivity pulse for a time range.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SummaryResponse {
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub total_active_secs: i64,
    pub total_afk_secs: i64,
    pub productivity_pulse: f64,
    pub by_category: Vec<CategorySummary>,
    pub by_app: Vec<AppSummary>,
}

/// Categorized activity span returned by timeline queries.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct TimelineEntry {
    pub id: i64,
    pub start_ts: i64,
    pub end_ts: i64,
    pub duration_secs: i64,
    pub bundle_id: Option<String>,
    pub app_name: String,
    pub window_title: Option<String>,
    pub domain: Option<String>,
    pub is_afk: bool,
    pub category_id: Option<i64>,
    pub category_name: String,
    pub productivity_score: i32,
}

/// Computes a span's clipped duration within `[from, to]`.
pub fn effective_duration(span: &ActivitySpan, from: Option<i64>, to: Option<i64>) -> i64 {
    let start = from.map_or(span.start_ts, |f| span.start_ts.max(f));
    let end = to.map_or(span.end_ts, |t| span.end_ts.min(t));
    (end - start).max(0)
}

/// Aggregates category totals, app totals, AFK time, and productivity pulse for `[from, to]`.
pub fn compute_summary(
    storage: &Storage,
    from: Option<i64>,
    to: Option<i64>,
    include_afk: bool,
) -> Result<SummaryResponse, StorageError> {
    let spans = storage.query_spans(&SpanQuery {
        from,
        to,
        include_afk: true,
        limit: None,
        offset: None,
        descending: false,
    })?;
    let categories = storage.list_categories()?;
    let rules = storage.list_categorization_rules()?;
    let compiled = CompiledRuleSet::new(&rules, &categories);

    let mut total_active_secs = 0i64;
    let mut total_afk_secs = 0i64;
    let mut weighted_score_sum = 0i64;

    let mut cat_totals: HashMap<(Option<i64>, String, i32), i64> = HashMap::new();
    let mut app_totals: HashMap<(String, Option<String>), i64> = HashMap::new();

    for span in &spans {
        let dur = effective_duration(span, from, to);
        if span.is_afk {
            total_afk_secs += dur;
            if !include_afk {
                continue;
            }
        } else {
            total_active_secs += dur;
        }

        let resolved = compiled.categorize(
            span.bundle_id.as_deref(),
            &span.app_name,
            span.window_title.as_deref(),
            span.domain.as_deref(),
        );

        if !span.is_afk {
            weighted_score_sum += dur * i64::from(resolved.productivity_score);
        }

        *cat_totals
            .entry((
                resolved.category_id,
                resolved.category_name,
                resolved.productivity_score,
            ))
            .or_insert(0) += dur;

        *app_totals
            .entry((span.app_name.clone(), span.bundle_id.clone()))
            .or_insert(0) += dur;
    }

    let mut by_category: Vec<CategorySummary> = cat_totals
        .into_iter()
        .map(
            |((category_id, category_name, productivity_score), duration_secs)| CategorySummary {
                category_id,
                category_name,
                productivity_score,
                duration_secs,
            },
        )
        .collect();
    by_category.sort_by_key(|summary| std::cmp::Reverse(summary.duration_secs));

    let mut by_app: Vec<AppSummary> = app_totals
        .into_iter()
        .map(|((app_name, bundle_id), duration_secs)| AppSummary {
            app_name,
            bundle_id,
            duration_secs,
        })
        .collect();
    by_app.sort_by_key(|summary| std::cmp::Reverse(summary.duration_secs));

    // Normalized RescueTime-style pulse on [0, 100] from average score in [-2, 2].
    let productivity_pulse = if total_active_secs > 0 {
        let avg = weighted_score_sum as f64 / total_active_secs as f64;
        ((avg + 2.0) / 4.0) * 100.0
    } else {
        50.0
    };

    Ok(SummaryResponse {
        from,
        to,
        total_active_secs,
        total_afk_secs,
        productivity_pulse,
        by_category,
        by_app,
    })
}

/// Queries spans and resolves each span's category using pre-compiled rules.
pub fn compute_timeline(
    storage: &Storage,
    query: &SpanQuery,
) -> Result<Vec<TimelineEntry>, StorageError> {
    let spans = storage.query_spans(query)?;
    let categories = storage.list_categories()?;
    let rules = storage.list_categorization_rules()?;
    let compiled = CompiledRuleSet::new(&rules, &categories);

    Ok(spans
        .into_iter()
        .map(|span| {
            let duration_secs = effective_duration(&span, query.from, query.to);
            let resolved = compiled.categorize(
                span.bundle_id.as_deref(),
                &span.app_name,
                span.window_title.as_deref(),
                span.domain.as_deref(),
            );
            TimelineEntry {
                id: span.id,
                start_ts: span.start_ts,
                end_ts: span.end_ts,
                duration_secs,
                bundle_id: span.bundle_id,
                app_name: span.app_name,
                window_title: span.window_title,
                domain: span.domain,
                is_afk: span.is_afk,
                category_id: resolved.category_id,
                category_name: resolved.category_name,
                productivity_score: resolved.productivity_score,
            }
        })
        .collect())
}

/// Formats activity spans as RFC 4180 CSV.
pub fn spans_to_csv(spans: &[ActivitySpan]) -> String {
    let mut out =
        String::from("id,start_ts,end_ts,duration_secs,bundle_id,app_name,window_title,is_afk\n");
    for s in spans {
        let dur = (s.end_ts - s.start_ts).max(0);
        let bundle = csv_escape(s.bundle_id.as_deref().unwrap_or(""));
        let app = csv_escape(&s.app_name);
        let title = csv_escape(s.window_title.as_deref().unwrap_or(""));
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{}\n",
            s.id, s.start_ts, s.end_ts, dur, bundle, app, title, s.is_afk
        ));
    }
    out
}

fn csv_escape(val: &str) -> String {
    if val.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", val.replace('"', "\"\""))
    } else {
        val.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{NewCategorizationRule, NewCategory};
    use crate::storage::NewSpan;

    #[test]
    fn compiled_rule_set_orders_by_priority_and_falls_back() {
        let categories = vec![
            Category {
                id: 1,
                name: "Development".to_string(),
                productivity_score: 2,
                color: None,
            },
            Category {
                id: 2,
                name: "Entertainment".to_string(),
                productivity_score: -2,
                color: None,
            },
            Category {
                id: 3,
                name: "Uncategorized".to_string(),
                productivity_score: 0,
                color: None,
            },
        ];
        let rules = vec![
            CategorizationRule {
                id: 1,
                category_id: 2,
                priority: 10,
                match_field: MatchField::AppName,
                match_type: MatchType::Exact,
                pattern: "Safari".to_string(),
            },
            CategorizationRule {
                id: 2,
                category_id: 1,
                priority: 50,
                match_field: MatchField::WindowTitle,
                match_type: MatchType::Regex,
                pattern: r"(?i)rust|docs\.rs".to_string(),
            },
        ];

        let compiled = CompiledRuleSet::new(&rules, &categories);
        let dev = compiled.categorize(
            Some("com.apple.Safari"),
            "Safari",
            Some("docs.rs - tokio"),
            None,
        );
        assert_eq!(dev.category_name, "Development");
        assert_eq!(dev.productivity_score, 2);

        let fallback = compiled.categorize(None, "Notes", Some("Groceries"), None);
        assert_eq!(fallback.category_name, "Uncategorized");
        assert_eq!(fallback.category_id, Some(3));
    }

    #[test]
    fn effective_duration_clips_to_bounds() {
        let span = ActivitySpan {
            id: 1,
            start_ts: 100,
            end_ts: 200,
            bundle_id: None,
            app_name: "Code".to_string(),
            window_title: None,
            domain: None,
            is_afk: false,
        };
        assert_eq!(effective_duration(&span, Some(120), Some(180)), 60);
        assert_eq!(effective_duration(&span, Some(250), Some(300)), 0);
        assert_eq!(effective_duration(&span, None, None), 100);
    }

    #[test]
    fn compute_summary_and_timeline_aggregate_correctly() {
        let storage = Storage::open_in_memory().expect("db");
        let dev = storage
            .create_category(&NewCategory {
                name: "Engineering".to_string(),
                productivity_score: 2,
                color: None,
            })
            .expect("cat");
        storage
            .create_categorization_rule(&NewCategorizationRule {
                category_id: dev.id,
                priority: 100,
                match_field: MatchField::AppName,
                match_type: MatchType::Exact,
                pattern: "Zed".to_string(),
            })
            .expect("rule");

        storage
            .insert_span(&NewSpan {
                start_ts: 1000,
                end_ts: 1120,
                bundle_id: Some("dev.zed.Zed"),
                app_name: "Zed",
                window_title: Some("lib.rs"),
                domain: None,
                is_afk: false,
            })
            .expect("s1");
        storage
            .insert_span(&NewSpan {
                start_ts: 1120,
                end_ts: 1180,
                bundle_id: None,
                app_name: "Idle",
                window_title: None,
                domain: None,
                is_afk: true,
            })
            .expect("s2");

        let summary = compute_summary(&storage, Some(1000), Some(1200), false).expect("summary");
        assert_eq!(summary.total_active_secs, 120);
        assert_eq!(summary.total_afk_secs, 60);
        assert!((summary.productivity_pulse - 100.0).abs() < 0.01);
        assert_eq!(summary.by_category.len(), 1);
        assert_eq!(summary.by_category[0].category_name, "Engineering");

        let timeline = compute_timeline(
            &storage,
            &SpanQuery {
                from: Some(1000),
                to: Some(1200),
                include_afk: false,
                limit: None,
                offset: None,
                descending: true,
            },
        )
        .expect("timeline");
        assert_eq!(timeline.len(), 1);
        assert_eq!(timeline[0].duration_secs, 120);
        assert_eq!(timeline[0].category_name, "Engineering");
    }

    #[test]
    fn spans_to_csv_escapes_rfc4180_fields() {
        let spans = vec![ActivitySpan {
            id: 7,
            start_ts: 10,
            end_ts: 25,
            bundle_id: Some("com.apple.Safari".to_string()),
            app_name: "Safari".to_string(),
            window_title: Some("Docs, \"Rust\" Guide".to_string()),
            domain: None,
            is_afk: false,
        }];
        let csv = spans_to_csv(&spans);
        assert!(csv.contains("\"Docs, \"\"Rust\"\" Guide\""));
        assert!(csv.contains("7,10,25,15,com.apple.Safari,Safari,"));
    }

    #[test]
    fn compiled_rule_set_matches_all_fields_and_ignores_invalid_regex() {
        let categories = vec![
            Category {
                id: 1,
                name: "Bundle".to_string(),
                productivity_score: 2,
                color: None,
            },
            Category {
                id: 2,
                name: "Contains".to_string(),
                productivity_score: 1,
                color: None,
            },
            Category {
                id: 3,
                name: "Domain".to_string(),
                productivity_score: -1,
                color: None,
            },
        ];
        let rules = vec![
            CategorizationRule {
                id: 1,
                category_id: 1,
                priority: 100,
                match_field: MatchField::BundleId,
                match_type: MatchType::Exact,
                pattern: "com.example.App".to_string(),
            },
            CategorizationRule {
                id: 2,
                category_id: 99,
                priority: 90,
                match_field: MatchField::AppName,
                match_type: MatchType::Contains,
                pattern: "browser".to_string(),
            },
            CategorizationRule {
                id: 3,
                category_id: 2,
                priority: 80,
                match_field: MatchField::WindowTitle,
                match_type: MatchType::Regex,
                pattern: "(".to_string(),
            },
            CategorizationRule {
                id: 4,
                category_id: 2,
                priority: 70,
                match_field: MatchField::WindowTitle,
                match_type: MatchType::Contains,
                pattern: "Docs".to_string(),
            },
            CategorizationRule {
                id: 5,
                category_id: 3,
                priority: 60,
                match_field: MatchField::Domain,
                match_type: MatchType::Exact,
                pattern: "example.com".to_string(),
            },
        ];

        let compiled = CompiledRuleSet::new(&rules, &categories);
        assert_eq!(
            compiled
                .categorize(Some("com.example.App"), "Other", None, None)
                .category_name,
            "Bundle"
        );
        // The missing-category rule is skipped and the invalid regex never matches.
        assert_eq!(
            compiled
                .categorize(None, "Browser", Some("Project Docs"), Some("example.com"))
                .category_name,
            "Contains"
        );
        assert_eq!(
            compiled
                .categorize(None, "Browser", Some("x"), Some("example.com"))
                .category_name,
            "Domain"
        );
        assert_eq!(
            compiled
                .categorize(None, "Unknown", None, None)
                .category_name,
            "Uncategorized"
        );
    }

    #[test]
    fn compiled_rule_set_tie_breaks_by_id_and_defaults_without_uncategorized() {
        let categories = vec![
            Category {
                id: 1,
                name: "First".to_string(),
                productivity_score: 1,
                color: None,
            },
            Category {
                id: 2,
                name: "Second".to_string(),
                productivity_score: 2,
                color: None,
            },
        ];
        let rules = vec![
            CategorizationRule {
                id: 5,
                category_id: 2,
                priority: 10,
                match_field: MatchField::AppName,
                match_type: MatchType::Exact,
                pattern: "App".to_string(),
            },
            CategorizationRule {
                id: 2,
                category_id: 1,
                priority: 10,
                match_field: MatchField::AppName,
                match_type: MatchType::Exact,
                pattern: "App".to_string(),
            },
        ];
        let compiled = CompiledRuleSet::new(&rules, &categories);
        assert_eq!(
            compiled.categorize(None, "App", None, None).category_name,
            "First"
        );

        let fallback = compiled.categorize(None, "Other", None, None);
        assert_eq!(fallback.category_id, None);
        assert_eq!(fallback.category_name, "Uncategorized");
        assert_eq!(fallback.productivity_score, 0);
    }

    #[test]
    fn effective_duration_handles_negative_and_partial_overlap() {
        let span = ActivitySpan {
            id: 1,
            start_ts: 100,
            end_ts: 200,
            bundle_id: None,
            app_name: "Code".to_string(),
            window_title: None,
            domain: None,
            is_afk: false,
        };
        assert_eq!(effective_duration(&span, Some(50), None), 100);
        assert_eq!(effective_duration(&span, None, Some(150)), 50);
        assert_eq!(effective_duration(&span, Some(150), Some(150)), 0);

        let inverted = ActivitySpan { end_ts: 50, ..span };
        assert_eq!(effective_duration(&inverted, None, None), 0);
    }

    #[test]
    fn summary_includes_afk_only_when_requested_and_handles_empty_ranges() {
        let storage = Storage::open_in_memory().expect("db");
        let cat = storage
            .create_category(&NewCategory {
                name: "Custom".to_string(),
                productivity_score: -2,
                color: Some("#000000".to_string()),
            })
            .expect("cat");
        storage
            .create_categorization_rule(&NewCategorizationRule {
                category_id: cat.id,
                priority: 100,
                match_field: MatchField::Domain,
                match_type: MatchType::Exact,
                pattern: "example.com".to_string(),
            })
            .expect("rule");

        storage
            .insert_span(&NewSpan {
                start_ts: 100,
                end_ts: 160,
                bundle_id: None,
                app_name: "Browser",
                window_title: None,
                domain: Some("example.com"),
                is_afk: false,
            })
            .expect("active");
        storage
            .insert_span(&NewSpan {
                start_ts: 160,
                end_ts: 200,
                bundle_id: None,
                app_name: "Idle",
                window_title: None,
                domain: None,
                is_afk: true,
            })
            .expect("afk");

        let active_only = compute_summary(&storage, Some(100), Some(200), false).expect("summary");
        assert_eq!(active_only.total_active_secs, 60);
        assert_eq!(active_only.total_afk_secs, 40);
        assert_eq!(active_only.by_category.len(), 1);
        assert_eq!(active_only.by_category[0].category_name, "Custom");
        assert_eq!(active_only.by_app.len(), 1);
        assert_eq!(active_only.productivity_pulse, 0.0);

        let with_afk = compute_summary(&storage, Some(100), Some(200), true).expect("summary");
        assert_eq!(with_afk.total_active_secs, 60);
        assert_eq!(with_afk.total_afk_secs, 40);
        assert_eq!(with_afk.by_app.len(), 2);
        assert_eq!(with_afk.by_category.len(), 2);
        assert_eq!(with_afk.by_category[0].category_name, "Custom");
        assert_eq!(with_afk.by_category[0].duration_secs, 60);
        assert_eq!(with_afk.by_category[1].category_name, "Uncategorized");
        assert_eq!(with_afk.by_category[1].duration_secs, 40);
        assert_eq!(with_afk.productivity_pulse, 0.0);

        let empty = compute_summary(&storage, Some(500), Some(600), false).expect("empty");
        assert_eq!(empty.total_active_secs, 0);
        assert_eq!(empty.total_afk_secs, 0);
        assert_eq!(empty.productivity_pulse, 50.0);
        assert!(empty.by_category.is_empty());
        assert!(empty.by_app.is_empty());
    }

    #[test]
    fn timeline_clips_durations_and_can_include_afk_spans() {
        let storage = Storage::open_in_memory().expect("db");
        storage
            .insert_span(&NewSpan {
                start_ts: 100,
                end_ts: 250,
                bundle_id: Some("com.example.Browser"),
                app_name: "Browser",
                window_title: Some("Rust docs"),
                domain: None,
                is_afk: false,
            })
            .expect("active");
        storage
            .insert_span(&NewSpan {
                start_ts: 250,
                end_ts: 300,
                bundle_id: None,
                app_name: "Idle",
                window_title: None,
                domain: None,
                is_afk: true,
            })
            .expect("afk");

        let timeline = compute_timeline(
            &storage,
            &SpanQuery {
                from: Some(150),
                to: Some(280),
                include_afk: true,
                limit: None,
                offset: None,
                descending: true,
            },
        )
        .expect("timeline");
        assert_eq!(timeline.len(), 2);
        assert_eq!(timeline[0].app_name, "Idle");
        assert_eq!(timeline[0].duration_secs, 30);
        assert!(timeline[0].is_afk);
        assert_eq!(timeline[1].app_name, "Browser");
        assert_eq!(timeline[1].duration_secs, 100);
        assert_eq!(timeline[1].category_name, "Uncategorized");
    }

    #[test]
    fn spans_to_csv_handles_empty_input_escaping_and_negative_durations() {
        assert_eq!(
            spans_to_csv(&[]),
            "id,start_ts,end_ts,duration_secs,bundle_id,app_name,window_title,is_afk\n"
        );

        let spans = vec![
            ActivitySpan {
                id: 1,
                start_ts: 50,
                end_ts: 40,
                bundle_id: None,
                app_name: "App\nName".to_string(),
                window_title: Some("line1\r\nline2".to_string()),
                domain: None,
                is_afk: true,
            },
            ActivitySpan {
                id: 2,
                start_ts: 10,
                end_ts: 20,
                bundle_id: Some("id".to_string()),
                app_name: "Plain".to_string(),
                window_title: None,
                domain: None,
                is_afk: false,
            },
        ];
        let csv = spans_to_csv(&spans);
        assert!(csv.contains("1,50,40,0,,\"App\nName\",\"line1\r\nline2\",true\n"));
        assert!(csv.contains("2,10,20,10,id,Plain,,false\n"));
    }
}
