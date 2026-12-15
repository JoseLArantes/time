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
mod tests;
