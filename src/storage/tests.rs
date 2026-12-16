use super::*;
use crate::rules::{MatchField, MatchType, PrivacyAction};
use tempfile::tempdir;

#[test]
fn wal_mode_and_file_permissions_are_enforced() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("time.db");
    let storage = Storage::open(&db_path).expect("open storage");

    assert_eq!(
        storage.schema_version().expect("schema"),
        LATEST_SCHEMA_VERSION
    );
    assert_eq!(
        storage.journal_mode().expect("journal").to_lowercase(),
        "wal"
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&db_path)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn insert_and_extend_span_roundtrip() {
    let storage = Storage::open_in_memory().expect("in-memory");
    let id = storage
        .insert_span(&NewSpan {
            start_ts: 1000,
            end_ts: 1005,
            bundle_id: Some("com.apple.Terminal"),
            app_name: "Terminal",
            window_title: Some("zsh"),
            domain: None,
            is_afk: false,
        })
        .expect("insert");
    storage.extend_span(id, 1015).expect("extend");

    let spans = storage
        .query_spans(&SpanQuery {
            from: Some(900),
            to: Some(1100),
            include_afk: false,
            limit: None,
            offset: None,
            descending: false,
        })
        .expect("query");

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_ts, 1000);
    assert_eq!(spans[0].end_ts, 1015);
}

#[test]
fn seed_catalog_loads_all_categories_and_is_idempotent() {
    let storage = Storage::open_in_memory().expect("in-memory");
    let cats = storage.list_categories().expect("categories");
    let rules = storage.list_categorization_rules().expect("rules");
    let priv_rules = storage.list_privacy_rules().expect("privacy");

    assert_eq!(cats.len(), 16);
    assert!(rules.len() >= 150);
    assert!(priv_rules.len() >= 6);
    assert!(rules
        .iter()
        .any(|rule| rule.pattern == "com.microsoft.VSCode"));
    assert!(rules
        .iter()
        .any(|rule| rule.pattern == "google-chrome.desktop" && rule.priority == 55));
    assert!(rules
        .iter()
        .any(|rule| rule.pattern == "Code.exe" && rule.priority == 50));
    let macos_patterns: std::collections::HashSet<&str> = rules
        .iter()
        .filter(|rule| rule.priority == 60)
        .map(|rule| rule.pattern.as_str())
        .collect();
    assert!(rules
        .iter()
        .filter(|rule| rule.priority == 50)
        .all(|rule| !macos_patterns.contains(rule.pattern.as_str())));

    // Re-applying seed catalog should not duplicate categories or rules
    storage
        .with_conn(seed::apply_seed_catalog)
        .expect("idempotent re-seed");
    assert_eq!(storage.list_categories().expect("cats").len(), 16);
    assert_eq!(
        storage.list_categorization_rules().expect("rules").len(),
        rules.len()
    );
    assert_eq!(
        storage.list_privacy_rules().expect("privacy").len(),
        priv_rules.len()
    );
}

#[test]
fn manual_timer_start_auto_stop_and_crud() {
    let storage = Storage::open_in_memory().expect("in-memory");
    let cats = storage.list_categories().expect("cats");
    let dev_id = cats[0].id;

    let first = storage
        .start_manual_timer("API design", Some(dev_id), 1000)
        .expect("start first");
    assert_eq!(first.end_ts, None);
    assert_eq!(first.description, "API design");

    // Starting a second timer auto-stops the first
    let second = storage
        .start_manual_timer("Code review", Some(dev_id), 1300)
        .expect("start second");
    assert_eq!(second.end_ts, None);

    let stopped = storage
        .stop_manual_timer(1600)
        .expect("stop")
        .expect("some stopped");
    assert_eq!(stopped.id, second.id);
    assert_eq!(stopped.end_ts, Some(1600));
    assert_eq!(stopped.duration_secs, 300);

    let manual = storage
        .create_manual_entry("Retrospective", None, 2000, 2900, 3000)
        .expect("create manual");
    assert_eq!(manual.duration_secs, 900);

    let updated = storage
        .update_manual_entry(manual.id, "Sprint Retro", Some(dev_id), None, None, 3000)
        .expect("update");
    assert_eq!(updated.description, "Sprint Retro");

    let list = storage
        .list_manual_entries(None, None, None, 3000)
        .expect("list");
    assert_eq!(list.len(), 3);

    storage.delete_manual_entry(manual.id).expect("delete");
    assert_eq!(
        storage
            .list_manual_entries(None, None, None, 3000)
            .expect("list")
            .len(),
        2
    );
}

#[test]
fn privacy_rule_cache_populates_and_invalidates_on_mutations() {
    let storage = Storage::open_in_memory().expect("in-memory");
    let initial = storage.list_privacy_rules().expect("initial");
    let initial_len = initial.len();

    // Warm cache is populated
    assert!(storage.privacy_rules_cache.read().expect("read").is_some());

    let created = storage
        .create_privacy_rule(&NewPrivacyRule {
            action: PrivacyAction::Ignore,
            match_field: MatchField::AppName,
            match_type: MatchType::Exact,
            pattern: "PrivateApp".to_string(),
        })
        .expect("create");
    assert!(storage.privacy_rules_cache.read().expect("read").is_none());

    let after_create = storage.list_privacy_rules().expect("after create");
    assert_eq!(after_create.len(), initial_len + 1);

    storage
        .update_privacy_rule(
            created.id,
            &NewPrivacyRule {
                action: PrivacyAction::RedactTitle,
                match_field: MatchField::AppName,
                match_type: MatchType::Contains,
                pattern: "Private".to_string(),
            },
        )
        .expect("update");
    let after_update = storage.list_privacy_rules().expect("after update");
    let found = after_update
        .iter()
        .find(|r| r.id == created.id)
        .expect("updated rule");
    assert_eq!(found.action, PrivacyAction::RedactTitle);
    assert_eq!(found.pattern, "Private");

    storage.delete_privacy_rule(created.id).expect("delete");
    let after_delete = storage.list_privacy_rules().expect("after delete");
    assert_eq!(after_delete.len(), initial_len);
}

#[test]
fn query_spans_filters_orders_paginates_and_roundtrips_domain() {
    let storage = Storage::open_in_memory().expect("in-memory");
    let a = storage
        .insert_span(&NewSpan {
            start_ts: 100,
            end_ts: 200,
            bundle_id: Some("bundle.a"),
            app_name: "A",
            window_title: Some("title a"),
            domain: Some("a.example.com"),
            is_afk: false,
        })
        .expect("a");
    storage
        .insert_span(&NewSpan {
            start_ts: 150,
            end_ts: 250,
            bundle_id: None,
            app_name: "Idle",
            window_title: None,
            domain: None,
            is_afk: true,
        })
        .expect("afk");
    storage
        .insert_span(&NewSpan {
            start_ts: 300,
            end_ts: 400,
            bundle_id: None,
            app_name: "C",
            window_title: None,
            domain: None,
            is_afk: false,
        })
        .expect("c");

    let active_in_range = storage
        .query_spans(&SpanQuery {
            from: Some(180),
            to: Some(320),
            include_afk: false,
            limit: None,
            offset: None,
            descending: false,
        })
        .expect("query");
    assert_eq!(active_in_range.len(), 2);
    assert_eq!(active_in_range[0].id, a);
    assert_eq!(active_in_range[0].domain.as_deref(), Some("a.example.com"));
    assert_eq!(active_in_range[1].app_name, "C");

    let descending = storage
        .query_spans(&SpanQuery {
            from: Some(180),
            to: Some(320),
            include_afk: false,
            limit: None,
            offset: None,
            descending: true,
        })
        .expect("desc");
    assert_eq!(descending[0].app_name, "C");

    let limited = storage
        .query_spans(&SpanQuery {
            from: Some(180),
            to: Some(320),
            include_afk: false,
            limit: Some(1),
            offset: Some(1),
            descending: false,
        })
        .expect("limited");
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0].app_name, "C");

    let offset_only = storage
        .query_spans(&SpanQuery {
            from: None,
            to: None,
            include_afk: true,
            limit: None,
            offset: Some(1),
            descending: false,
        })
        .expect("offset only");
    assert_eq!(offset_only.len(), 2);
    assert_eq!(offset_only[0].app_name, "Idle");

    let afk_only = storage
        .query_spans(&SpanQuery {
            from: None,
            to: None,
            include_afk: true,
            limit: Some(10),
            offset: Some(0),
            descending: false,
        })
        .expect("all");
    assert_eq!(afk_only.len(), 3);

    let err = storage.extend_span(9999, 500).expect_err("missing span");
    assert!(matches!(err, StorageError::NotFound(msg) if msg.contains("span 9999")));
}

#[test]
fn category_crud_validates_input_and_reports_not_found() {
    let storage = Storage::open_in_memory().expect("in-memory");
    let initial = storage.list_categories().expect("initial").len();

    let created = storage
        .create_category(&NewCategory {
            name: "  Writing  ".to_string(),
            productivity_score: 2,
            color: Some("#abcdef".to_string()),
        })
        .expect("create");
    assert_eq!(created.name, "Writing");
    assert_eq!(created.productivity_score, 2);
    assert_eq!(created.color.as_deref(), Some("#abcdef"));
    assert_eq!(storage.list_categories().expect("list").len(), initial + 1);

    let updated = storage
        .update_category(
            created.id,
            &NewCategory {
                name: "Writing & Notes".to_string(),
                productivity_score: -1,
                color: None,
            },
        )
        .expect("update");
    assert_eq!(updated.name, "Writing & Notes");
    assert_eq!(updated.productivity_score, -1);
    assert_eq!(updated.color, None);

    let empty_name = storage
        .create_category(&NewCategory {
            name: "   ".to_string(),
            productivity_score: 0,
            color: None,
        })
        .expect_err("empty name");
    assert!(matches!(empty_name, StorageError::InvalidInput(_)));

    let bad_score = storage
        .create_category(&NewCategory {
            name: "Too Good".to_string(),
            productivity_score: 3,
            color: None,
        })
        .expect_err("bad score");
    assert!(matches!(bad_score, StorageError::InvalidInput(_)));

    let duplicate = storage
        .create_category(&NewCategory {
            name: "Writing & Notes".to_string(),
            productivity_score: 0,
            color: None,
        })
        .expect_err("duplicate name");
    assert!(matches!(duplicate, StorageError::Sqlite(_)));

    let update_missing = storage
        .update_category(
            9999,
            &NewCategory {
                name: "Ghost".to_string(),
                productivity_score: 0,
                color: None,
            },
        )
        .expect_err("missing update");
    assert!(matches!(update_missing, StorageError::NotFound(_)));

    let update_invalid = storage
        .update_category(
            created.id,
            &NewCategory {
                name: "".to_string(),
                productivity_score: 0,
                color: None,
            },
        )
        .expect_err("invalid update");
    assert!(matches!(update_invalid, StorageError::InvalidInput(_)));

    storage.delete_category(created.id).expect("delete");
    let delete_missing = storage
        .delete_category(created.id)
        .expect_err("missing delete");
    assert!(matches!(delete_missing, StorageError::NotFound(_)));
    assert_eq!(storage.list_categories().expect("list").len(), initial);
}

#[test]
fn categorization_rule_crud_validates_and_orders() {
    let storage = Storage::open_in_memory().expect("in-memory");
    let cat = storage
        .create_category(&NewCategory {
            name: "Testing".to_string(),
            productivity_score: 1,
            color: None,
        })
        .expect("cat");

    let missing_category = storage
        .create_categorization_rule(&NewCategorizationRule {
            category_id: 9999,
            priority: 10,
            match_field: MatchField::AppName,
            match_type: MatchType::Exact,
            pattern: "X".to_string(),
        })
        .expect_err("missing category");
    assert!(matches!(missing_category, StorageError::NotFound(_)));

    let empty_pattern = storage
        .create_categorization_rule(&NewCategorizationRule {
            category_id: cat.id,
            priority: 10,
            match_field: MatchField::AppName,
            match_type: MatchType::Exact,
            pattern: " ".to_string(),
        })
        .expect_err("empty pattern");
    assert!(matches!(empty_pattern, StorageError::InvalidInput(_)));

    let bad_regex = storage
        .create_categorization_rule(&NewCategorizationRule {
            category_id: cat.id,
            priority: 10,
            match_field: MatchField::AppName,
            match_type: MatchType::Regex,
            pattern: "[".to_string(),
        })
        .expect_err("bad regex");
    assert!(matches!(bad_regex, StorageError::InvalidInput(_)));

    let created = storage
        .create_categorization_rule(&NewCategorizationRule {
            category_id: cat.id,
            priority: 1000,
            match_field: MatchField::Domain,
            match_type: MatchType::Contains,
            pattern: "test.example".to_string(),
        })
        .expect("create");
    assert_eq!(created.priority, 1000);
    assert_eq!(created.match_field, MatchField::Domain);

    let rules = storage.list_categorization_rules().expect("list");
    assert_eq!(rules[0].id, created.id);
    for pair in rules.windows(2) {
        assert!(
            pair[0].priority > pair[1].priority
                || (pair[0].priority == pair[1].priority && pair[0].id < pair[1].id)
        );
    }

    let updated = storage
        .update_categorization_rule(
            created.id,
            &NewCategorizationRule {
                category_id: cat.id,
                priority: -5,
                match_field: MatchField::BundleId,
                match_type: MatchType::Exact,
                pattern: "com.example.Test".to_string(),
            },
        )
        .expect("update");
    assert_eq!(updated.priority, -5);
    assert_eq!(updated.match_field, MatchField::BundleId);
    assert_eq!(updated.match_type, MatchType::Exact);

    let update_missing = storage
        .update_categorization_rule(
            9999,
            &NewCategorizationRule {
                category_id: cat.id,
                priority: 0,
                match_field: MatchField::AppName,
                match_type: MatchType::Exact,
                pattern: "X".to_string(),
            },
        )
        .expect_err("missing update");
    assert!(matches!(update_missing, StorageError::NotFound(_)));

    let update_invalid = storage
        .update_categorization_rule(
            created.id,
            &NewCategorizationRule {
                category_id: cat.id,
                priority: 0,
                match_field: MatchField::AppName,
                match_type: MatchType::Regex,
                pattern: "(".to_string(),
            },
        )
        .expect_err("invalid update");
    assert!(matches!(update_invalid, StorageError::InvalidInput(_)));

    storage
        .delete_categorization_rule(created.id)
        .expect("delete");
    let delete_missing = storage
        .delete_categorization_rule(created.id)
        .expect_err("missing delete");
    assert!(matches!(delete_missing, StorageError::NotFound(_)));
}

#[test]
fn privacy_rule_crud_rejects_domain_and_missing_ids() {
    let storage = Storage::open_in_memory().expect("in-memory");
    let initial_len = storage.list_privacy_rules().expect("initial").len();

    let domain = storage
        .create_privacy_rule(&NewPrivacyRule {
            action: PrivacyAction::Ignore,
            match_field: MatchField::Domain,
            match_type: MatchType::Exact,
            pattern: "example.com".to_string(),
        })
        .expect_err("domain unsupported");
    assert!(matches!(domain, StorageError::InvalidInput(_)));

    let bad_regex = storage
        .create_privacy_rule(&NewPrivacyRule {
            action: PrivacyAction::RedactTitle,
            match_field: MatchField::AppName,
            match_type: MatchType::Regex,
            pattern: "[".to_string(),
        })
        .expect_err("bad regex");
    assert!(matches!(bad_regex, StorageError::InvalidInput(_)));

    let created = storage
        .create_privacy_rule(&NewPrivacyRule {
            action: PrivacyAction::Ignore,
            match_field: MatchField::BundleId,
            match_type: MatchType::Exact,
            pattern: "com.example.Private".to_string(),
        })
        .expect("create");
    assert_eq!(created.action, PrivacyAction::Ignore);

    let update_domain = storage
        .update_privacy_rule(
            created.id,
            &NewPrivacyRule {
                action: PrivacyAction::Ignore,
                match_field: MatchField::Domain,
                match_type: MatchType::Exact,
                pattern: "x".to_string(),
            },
        )
        .expect_err("domain update");
    assert!(matches!(update_domain, StorageError::InvalidInput(_)));

    let update_missing = storage
        .update_privacy_rule(
            9999,
            &NewPrivacyRule {
                action: PrivacyAction::RedactTitle,
                match_field: MatchField::AppName,
                match_type: MatchType::Contains,
                pattern: "x".to_string(),
            },
        )
        .expect_err("missing update");
    assert!(matches!(update_missing, StorageError::NotFound(_)));

    let delete_missing = storage
        .delete_privacy_rule(9999)
        .expect_err("missing delete");
    assert!(matches!(delete_missing, StorageError::NotFound(_)));

    let list = storage.list_privacy_rules().expect("list");
    assert_eq!(list.len(), initial_len + 1);
    assert!(list.iter().any(|rule| rule.id == created.id));
}

#[test]
fn manual_entry_validation_transitions_and_queries() {
    let storage = Storage::open_in_memory().expect("in-memory");
    let cats = storage.list_categories().expect("cats");
    let first_cat = cats[0].id;
    let second_cat = cats[1].id;

    assert_eq!(storage.get_active_manual_entry(1000).expect("none"), None);
    assert_eq!(storage.stop_manual_timer(1000).expect("no active"), None);

    let missing_cat_start = storage
        .start_manual_timer("bad", Some(9999), 1000)
        .expect_err("missing category");
    assert!(matches!(missing_cat_start, StorageError::NotFound(_)));

    let first = storage
        .start_manual_timer("  Focus  ", Some(first_cat), 1000)
        .expect("start first");
    assert_eq!(first.description, "Focus");
    assert_eq!(first.category_id, Some(first_cat));
    assert_eq!(first.category_name, Some(cats[0].name.clone()));
    assert_eq!(first.category_color, cats[0].color.clone());
    assert_eq!(first.end_ts, None);
    assert_eq!(
        storage
            .get_active_manual_entry(1100)
            .expect("active")
            .unwrap()
            .id,
        first.id
    );
    assert_eq!(
        storage
            .get_active_manual_entry(1100)
            .expect("active")
            .unwrap()
            .duration_secs,
        100
    );

    // Starting a second timer at an earlier timestamp clamps the auto-stop to start_ts.
    let second = storage
        .start_manual_timer("Second", Some(second_cat), 900)
        .expect("start second");
    let stopped_first = storage
        .list_manual_entries(None, None, None, 1000)
        .expect("list")
        .into_iter()
        .find(|entry| entry.id == first.id)
        .expect("first entry");
    assert_eq!(stopped_first.end_ts, Some(1000));
    assert_eq!(stopped_first.duration_secs, 0);
    assert_eq!(second.start_ts, 900);

    // Stopping before start also clamps to zero duration.
    let stopped_second = storage
        .stop_manual_timer(800)
        .expect("stop")
        .expect("entry");
    assert_eq!(stopped_second.end_ts, Some(900));
    assert_eq!(stopped_second.duration_secs, 0);

    let inverted = storage
        .create_manual_entry("bad", None, 100, 50, 1000)
        .expect_err("inverted range");
    assert!(matches!(inverted, StorageError::InvalidInput(_)));

    let missing_cat_create = storage
        .create_manual_entry("bad", Some(9999), 100, 200, 1000)
        .expect_err("missing category");
    assert!(matches!(missing_cat_create, StorageError::NotFound(_)));

    let manual = storage
        .create_manual_entry("  Retro  ", Some(first_cat), 2000, 2600, 3000)
        .expect("manual");
    assert_eq!(manual.description, "Retro");
    assert_eq!(manual.duration_secs, 600);
    assert_eq!(manual.category_name, Some(cats[0].name.clone()));

    let update_missing = storage
        .update_manual_entry(9999, "x", None, None, None, 3000)
        .expect_err("missing update");
    assert!(matches!(update_missing, StorageError::NotFound(_)));

    let update_bad_cat = storage
        .update_manual_entry(manual.id, "x", Some(9999), None, None, 3000)
        .expect_err("missing update category");
    assert!(matches!(update_bad_cat, StorageError::NotFound(_)));

    let update_inverted = storage
        .update_manual_entry(manual.id, "x", None, Some(2800), Some(2700), 3000)
        .expect_err("inverted update");
    assert!(matches!(update_inverted, StorageError::InvalidInput(_)));

    let updated = storage
        .update_manual_entry(
            manual.id,
            "  Retro 2 ",
            Some(second_cat),
            Some(2100),
            Some(2300),
            3000,
        )
        .expect("update");
    assert_eq!(updated.description, "Retro 2");
    assert_eq!(updated.category_id, Some(second_cat));
    assert_eq!(updated.start_ts, 2100);
    assert_eq!(updated.end_ts, Some(2300));
    assert_eq!(updated.duration_secs, 200);

    let active_update = storage
        .update_manual_entry(
            manual.id,
            "Still editing",
            Some(first_cat),
            None,
            None,
            3000,
        )
        .expect("active update");
    // end_ts stays Some(2300) because update only replaces when supplied.
    assert_eq!(active_update.end_ts, Some(2300));

    let list_range = storage
        .list_manual_entries(Some(2200), Some(2500), Some(10), 3000)
        .expect("list range");
    assert_eq!(list_range.len(), 1);
    assert_eq!(list_range[0].id, manual.id);

    let limited = storage
        .list_manual_entries(None, None, Some(2), 4000)
        .expect("list limited");
    assert_eq!(limited.len(), 2);
    assert_eq!(limited[0].start_ts, 2100);
    assert!(limited[0].start_ts >= limited[1].start_ts);

    storage.delete_manual_entry(manual.id).expect("delete");
    let delete_missing = storage
        .delete_manual_entry(manual.id)
        .expect_err("missing delete");
    assert!(matches!(delete_missing, StorageError::NotFound(_)));
}

#[test]
fn reopening_database_is_idempotent() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("nested").join("time.db");
    let first = Storage::open(&db_path).expect("open first");
    let schema_dir = db_path.parent().expect("parent").to_path_buf();
    drop(first);
    let second = Storage::open(&db_path).expect("open second");
    assert_eq!(
        second.schema_version().expect("schema"),
        LATEST_SCHEMA_VERSION
    );
    assert_eq!(second.list_categories().expect("cats").len(), 16);
    assert!(schema_dir.is_dir());
}
