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
