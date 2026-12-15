use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::collector::ActivitySample;
use crate::error::RuleError;

/// Activity category with a RescueTime-style productivity score (`-2` to `+2`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub productivity_score: i32,
    pub color: Option<String>,
}

/// Payload for creating or updating a category.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewCategory {
    pub name: String,
    pub productivity_score: i32,
    pub color: Option<String>,
}

/// Activity field evaluated by categorization and privacy rules.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MatchField {
    BundleId,
    AppName,
    WindowTitle,
    Domain,
}

impl MatchField {
    pub fn as_str(&self) -> &'static str {
        match self {
            MatchField::BundleId => "bundle_id",
            MatchField::AppName => "app_name",
            MatchField::WindowTitle => "window_title",
            MatchField::Domain => "domain",
        }
    }

    pub fn parse(s: &str) -> Result<Self, RuleError> {
        match s {
            "bundle_id" => Ok(MatchField::BundleId),
            "app_name" => Ok(MatchField::AppName),
            "window_title" => Ok(MatchField::WindowTitle),
            "domain" => Ok(MatchField::Domain),
            other => Err(RuleError::Invalid(format!("invalid match_field: {other}"))),
        }
    }
}

/// Pattern matching strategy for rules.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MatchType {
    Exact,
    Contains,
    Regex,
}

impl MatchType {
    pub fn as_str(&self) -> &'static str {
        match self {
            MatchType::Exact => "exact",
            MatchType::Contains => "contains",
            MatchType::Regex => "regex",
        }
    }

    pub fn parse(s: &str) -> Result<Self, RuleError> {
        match s {
            "exact" => Ok(MatchType::Exact),
            "contains" => Ok(MatchType::Contains),
            "regex" => Ok(MatchType::Regex),
            other => Err(RuleError::Invalid(format!("invalid match_type: {other}"))),
        }
    }
}

/// Rule mapping an activity span to a category.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CategorizationRule {
    pub id: i64,
    pub category_id: i64,
    pub priority: i32,
    pub match_field: MatchField,
    pub match_type: MatchType,
    pub pattern: String,
}

/// Payload for creating or updating a categorization rule.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewCategorizationRule {
    pub category_id: i64,
    pub priority: i32,
    pub match_field: MatchField,
    pub match_type: MatchType,
    pub pattern: String,
}

/// Action taken by a privacy rule prior to persistence.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyAction {
    Ignore,
    RedactTitle,
}

impl PrivacyAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            PrivacyAction::Ignore => "ignore",
            PrivacyAction::RedactTitle => "redact_title",
        }
    }

    pub fn parse(s: &str) -> Result<Self, RuleError> {
        match s {
            "ignore" => Ok(PrivacyAction::Ignore),
            "redact_title" => Ok(PrivacyAction::RedactTitle),
            other => Err(RuleError::Invalid(format!(
                "invalid privacy action: {other}"
            ))),
        }
    }
}

/// Rule controlling whether sensitive spans are dropped or have their window titles stripped.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrivacyRule {
    pub id: i64,
    pub action: PrivacyAction,
    pub match_field: MatchField,
    pub match_type: MatchType,
    pub pattern: String,
}

/// Payload for creating or updating a privacy rule.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewPrivacyRule {
    pub action: PrivacyAction,
    pub match_field: MatchField,
    pub match_type: MatchType,
    pub pattern: String,
}

/// Result of resolving a span against categorization rules.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResolvedCategory {
    pub category_id: Option<i64>,
    pub category_name: String,
    pub productivity_score: i32,
}

/// Result of evaluating privacy rules on an incoming sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyOutcome {
    Keep,
    RedactedTitle,
    Ignore,
}

/// Validates that a productivity score is within `[-2, 2]`.
pub fn validate_productivity_score(score: i32) -> Result<(), RuleError> {
    if (-2..=2).contains(&score) {
        Ok(())
    } else {
        Err(RuleError::Invalid(
            "productivity_score must be between -2 and 2".to_string(),
        ))
    }
}

/// Validates that a regex pattern compiles when `match_type` is `Regex`.
pub fn validate_pattern(match_type: &MatchType, pattern: &str) -> Result<(), RuleError> {
    if pattern.trim().is_empty() {
        return Err(RuleError::Invalid("pattern must not be empty".to_string()));
    }
    if *match_type == MatchType::Regex {
        Regex::new(pattern)
            .map_err(|e| RuleError::Invalid(format!("invalid regex pattern: {e}")))?;
    }
    Ok(())
}

/// Matches a field value against a rule's pattern.
pub fn matches_pattern(value: &str, match_type: &MatchType, pattern: &str) -> bool {
    match match_type {
        MatchType::Exact => value.eq_ignore_ascii_case(pattern),
        MatchType::Contains => value.to_lowercase().contains(&pattern.to_lowercase()),
        MatchType::Regex => Regex::new(pattern)
            .map(|re| re.is_match(value))
            .unwrap_or(false),
    }
}

fn field_value<'a>(
    field: &MatchField,
    bundle_id: Option<&'a str>,
    app_name: &'a str,
    window_title: Option<&'a str>,
    domain: Option<&'a str>,
) -> Option<&'a str> {
    match field {
        MatchField::BundleId => bundle_id,
        MatchField::AppName => Some(app_name),
        MatchField::WindowTitle => window_title,
        MatchField::Domain => domain,
    }
}

/// Evaluates privacy rules on a sample before persistence.
///
/// `Ignore` takes precedence over `RedactTitle`. `RedactTitle` clears `sample.window_title`.
pub fn evaluate_privacy(sample: &mut ActivitySample, rules: &[PrivacyRule]) -> PrivacyOutcome {
    for rule in rules.iter().filter(|r| r.action == PrivacyAction::Ignore) {
        let Some(val) = field_value(
            &rule.match_field,
            sample.bundle_id.as_deref(),
            &sample.app_name,
            sample.window_title.as_deref(),
            None,
        ) else {
            continue;
        };

        if matches_pattern(val, &rule.match_type, &rule.pattern) {
            return PrivacyOutcome::Ignore;
        }
    }

    let mut redacted = false;
    for rule in rules
        .iter()
        .filter(|r| r.action == PrivacyAction::RedactTitle)
    {
        let Some(val) = field_value(
            &rule.match_field,
            sample.bundle_id.as_deref(),
            &sample.app_name,
            sample.window_title.as_deref(),
            None,
        ) else {
            continue;
        };

        if matches_pattern(val, &rule.match_type, &rule.pattern) {
            sample.window_title = None;
            redacted = true;
        }
    }

    if redacted {
        PrivacyOutcome::RedactedTitle
    } else {
        PrivacyOutcome::Keep
    }
}

/// Resolves a span's category retroactively using ordered rules (`priority DESC, id ASC`).
pub fn categorize_span(
    bundle_id: Option<&str>,
    app_name: &str,
    window_title: Option<&str>,
    domain: Option<&str>,
    rules: &[CategorizationRule],
    categories: &[Category],
) -> ResolvedCategory {
    let mut ordered: Vec<&CategorizationRule> = rules.iter().collect();
    ordered.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));

    for rule in ordered {
        let Some(val) = field_value(&rule.match_field, bundle_id, app_name, window_title, domain)
        else {
            continue;
        };

        if matches_pattern(val, &rule.match_type, &rule.pattern) {
            if let Some(cat) = categories.iter().find(|c| c.id == rule.category_id) {
                return ResolvedCategory {
                    category_id: Some(cat.id),
                    category_name: cat.name.clone(),
                    productivity_score: cat.productivity_score,
                };
            }
        }
    }

    if let Some(uncat) = categories
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case("Uncategorized"))
    {
        return ResolvedCategory {
            category_id: Some(uncat.id),
            category_name: uncat.name.clone(),
            productivity_score: uncat.productivity_score,
        };
    }

    ResolvedCategory {
        category_id: None,
        category_name: "Uncategorized".to_string(),
        productivity_score: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_with(app: &str, title: Option<&str>, bundle: Option<&str>) -> ActivitySample {
        ActivitySample {
            timestamp: 1_700_000_000,
            bundle_id: bundle.map(str::to_string),
            app_name: app.to_string(),
            window_title: title.map(str::to_string),
            idle_secs: 0.0,
            is_screen_locked: false,
        }
    }

    #[test]
    fn privacy_ignore_precedes_redact() {
        let mut s = sample_with("Safari", Some("InPrivate - Bank"), Some("com.apple.Safari"));
        let rules = vec![
            PrivacyRule {
                id: 1,
                action: PrivacyAction::RedactTitle,
                match_field: MatchField::AppName,
                match_type: MatchType::Exact,
                pattern: "Safari".to_string(),
            },
            PrivacyRule {
                id: 2,
                action: PrivacyAction::Ignore,
                match_field: MatchField::WindowTitle,
                match_type: MatchType::Contains,
                pattern: "InPrivate".to_string(),
            },
        ];

        assert_eq!(evaluate_privacy(&mut s, &rules), PrivacyOutcome::Ignore);
    }

    #[test]
    fn privacy_redacts_window_title_only() {
        let mut s = sample_with(
            "1Password",
            Some("Vault - Secret"),
            Some("com.1password.1password"),
        );
        let rules = vec![PrivacyRule {
            id: 1,
            action: PrivacyAction::RedactTitle,
            match_field: MatchField::AppName,
            match_type: MatchType::Contains,
            pattern: "1password".to_string(),
        }];

        assert_eq!(
            evaluate_privacy(&mut s, &rules),
            PrivacyOutcome::RedactedTitle
        );
        assert_eq!(s.window_title, None);
    }

    #[test]
    fn categorization_respects_priority_and_fallback() {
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

        let dev = categorize_span(
            Some("com.apple.Safari"),
            "Safari",
            Some("docs.rs - tokio"),
            None,
            &rules,
            &categories,
        );
        assert_eq!(dev.category_name, "Development");
        assert_eq!(dev.productivity_score, 2);

        let fallback = categorize_span(None, "Notes", Some("Shopping"), None, &rules, &categories);
        assert_eq!(fallback.category_name, "Uncategorized");
        assert_eq!(fallback.productivity_score, 0);
    }

    #[test]
    fn rule_validation_returns_rule_error() {
        assert!(validate_productivity_score(3).is_err());
        assert!(validate_pattern(&MatchType::Regex, "[unclosed").is_err());
        assert!(MatchField::parse("unknown").is_err());
    }

    #[test]
    fn enum_string_roundtrips_and_rejects_unknown_values() {
        for (field, text) in [
            (MatchField::BundleId, "bundle_id"),
            (MatchField::AppName, "app_name"),
            (MatchField::WindowTitle, "window_title"),
            (MatchField::Domain, "domain"),
        ] {
            assert_eq!(field.as_str(), text);
            assert_eq!(MatchField::parse(text).expect("parse field"), field);
        }
        assert!(MatchField::parse("filesystem").is_err());

        for (kind, text) in [
            (MatchType::Exact, "exact"),
            (MatchType::Contains, "contains"),
            (MatchType::Regex, "regex"),
        ] {
            assert_eq!(kind.as_str(), text);
            assert_eq!(MatchType::parse(text).expect("parse kind"), kind);
        }
        assert!(MatchType::parse("glob").is_err());

        for (action, text) in [
            (PrivacyAction::Ignore, "ignore"),
            (PrivacyAction::RedactTitle, "redact_title"),
        ] {
            assert_eq!(action.as_str(), text);
            assert_eq!(PrivacyAction::parse(text).expect("parse action"), action);
        }
        assert!(PrivacyAction::parse("drop").is_err());
    }

    #[test]
    fn productivity_score_and_pattern_validation_boundaries() {
        for score in -2..=2 {
            validate_productivity_score(score).expect("valid score");
        }
        assert!(validate_productivity_score(-3).is_err());
        assert!(validate_productivity_score(3).is_err());

        validate_pattern(&MatchType::Exact, "literal").expect("exact pattern");
        validate_pattern(&MatchType::Contains, "substring").expect("contains pattern");
        validate_pattern(&MatchType::Regex, r"^foo\d+$").expect("regex pattern");
        assert!(validate_pattern(&MatchType::Exact, "   ").is_err());
        assert!(validate_pattern(&MatchType::Contains, "").is_err());
        assert!(validate_pattern(&MatchType::Regex, "(").is_err());
    }

    #[test]
    fn matches_pattern_supports_exact_contains_and_regex() {
        assert!(matches_pattern("Safari", &MatchType::Exact, "safari"));
        assert!(!matches_pattern("Safari", &MatchType::Exact, "Saf"));
        assert!(matches_pattern(
            "Safari Browser",
            &MatchType::Contains,
            "browser"
        ));
        assert!(!matches_pattern("Safari", &MatchType::Contains, "chrome"));
        assert!(matches_pattern(
            "docs.rs - tokio",
            &MatchType::Regex,
            r"docs\.rs"
        ));
        assert!(!matches_pattern("docs.rs", &MatchType::Regex, "("));
    }

    #[test]
    fn privacy_evaluation_keeps_clean_samples_and_skips_missing_fields() {
        let mut clean = sample_with("Notes", Some("Groceries"), None);
        assert_eq!(evaluate_privacy(&mut clean, &[]), PrivacyOutcome::Keep);
        assert_eq!(clean.window_title.as_deref(), Some("Groceries"));

        let rules = vec![
            PrivacyRule {
                id: 1,
                action: PrivacyAction::Ignore,
                match_field: MatchField::BundleId,
                match_type: MatchType::Exact,
                pattern: "com.example.Secret".to_string(),
            },
            PrivacyRule {
                id: 2,
                action: PrivacyAction::RedactTitle,
                match_field: MatchField::WindowTitle,
                match_type: MatchType::Contains,
                pattern: "secret".to_string(),
            },
            PrivacyRule {
                id: 3,
                action: PrivacyAction::RedactTitle,
                match_field: MatchField::Domain,
                match_type: MatchType::Contains,
                pattern: "anything".to_string(),
            },
        ];
        // BundleId is None so the ignore rule is skipped; title does not match.
        assert_eq!(evaluate_privacy(&mut clean, &rules), PrivacyOutcome::Keep);
        assert_eq!(clean.window_title.as_deref(), Some("Groceries"));
    }

    #[test]
    fn privacy_evaluation_matches_bundle_app_and_title_fields() {
        let rules = vec![
            PrivacyRule {
                id: 1,
                action: PrivacyAction::Ignore,
                match_field: MatchField::BundleId,
                match_type: MatchType::Exact,
                pattern: "com.secret.bank".to_string(),
            },
            PrivacyRule {
                id: 2,
                action: PrivacyAction::RedactTitle,
                match_field: MatchField::WindowTitle,
                match_type: MatchType::Regex,
                pattern: r"(?i)password".to_string(),
            },
        ];

        let mut by_bundle = sample_with("Bank", Some("Account"), Some("com.secret.bank"));
        assert_eq!(
            evaluate_privacy(&mut by_bundle, &rules),
            PrivacyOutcome::Ignore
        );

        let mut by_title = sample_with("Browser", Some("My Password"), None);
        assert_eq!(
            evaluate_privacy(&mut by_title, &rules),
            PrivacyOutcome::RedactedTitle
        );
        assert_eq!(by_title.window_title, None);

        let mut no_title = sample_with("Browser", None, None);
        assert_eq!(
            evaluate_privacy(&mut no_title, &rules),
            PrivacyOutcome::Keep
        );
    }

    #[test]
    fn categorization_matches_all_fields_and_handles_missing_category() {
        let categories = vec![
            Category {
                id: 1,
                name: "Development".to_string(),
                productivity_score: 2,
                color: Some("#fff".to_string()),
            },
            Category {
                id: 2,
                name: "Browsing".to_string(),
                productivity_score: 0,
                color: None,
            },
            Category {
                id: 3,
                name: "Uncategorized".to_string(),
                productivity_score: -1,
                color: None,
            },
        ];
        let rules = vec![
            CategorizationRule {
                id: 1,
                category_id: 99,
                priority: 100,
                match_field: MatchField::AppName,
                match_type: MatchType::Exact,
                pattern: "Code".to_string(),
            },
            CategorizationRule {
                id: 2,
                category_id: 1,
                priority: 90,
                match_field: MatchField::BundleId,
                match_type: MatchType::Exact,
                pattern: "dev.zed.Zed".to_string(),
            },
            CategorizationRule {
                id: 3,
                category_id: 1,
                priority: 90,
                match_field: MatchField::WindowTitle,
                match_type: MatchType::Contains,
                pattern: "rust".to_string(),
            },
            CategorizationRule {
                id: 4,
                category_id: 2,
                priority: 50,
                match_field: MatchField::Domain,
                match_type: MatchType::Exact,
                pattern: "example.com".to_string(),
            },
        ];

        let dev = categorize_span(
            Some("dev.zed.Zed"),
            "Zed",
            Some("main.rs"),
            None,
            &rules,
            &categories,
        );
        assert_eq!(dev.category_id, Some(1));
        assert_eq!(dev.category_name, "Development");
        assert_eq!(dev.productivity_score, 2);

        let by_title = categorize_span(
            Some("com.example.Browser"),
            "Browser",
            Some("Learning Rust"),
            None,
            &rules,
            &categories,
        );
        assert_eq!(by_title.category_id, Some(1));

        let by_domain = categorize_span(
            None,
            "Browser",
            None,
            Some("example.com"),
            &rules,
            &categories,
        );
        assert_eq!(by_domain.category_id, Some(2));

        // Rule with missing category falls through; matching title rule with same priority wins by lower id.
        let missing_cat = categorize_span(None, "Code", Some("Rust"), None, &rules, &categories);
        assert_eq!(missing_cat.category_name, "Development");

        let fallback = categorize_span(None, "Unknown", None, None, &rules, &categories);
        assert_eq!(fallback.category_id, Some(3));
        assert_eq!(fallback.productivity_score, -1);
    }

    #[test]
    fn categorization_without_uncategorized_category_returns_default() {
        let categories = vec![Category {
            id: 1,
            name: "Development".to_string(),
            productivity_score: 2,
            color: None,
        }];
        let fallback = categorize_span(None, "Unknown", None, None, &[], &categories);
        assert_eq!(fallback.category_id, None);
        assert_eq!(fallback.category_name, "Uncategorized");
        assert_eq!(fallback.productivity_score, 0);
    }
}
