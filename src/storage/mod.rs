use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::config::set_file_mode_0600;
use crate::error::StorageError;
use crate::rules::{
    validate_pattern, validate_productivity_score, CategorizationRule, Category, MatchField,
    MatchType, NewCategorizationRule, NewCategory, NewPrivacyRule, PrivacyAction, PrivacyRule,
};

/// Current database schema version.
pub const LATEST_SCHEMA_VERSION: i64 = 2;

const SEED_CATALOG_TSV: &str = include_str!("seed_catalog.tsv");

/// Persisted activity span record.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActivitySpan {
    pub id: i64,
    pub start_ts: i64,
    pub end_ts: i64,
    pub bundle_id: Option<String>,
    pub app_name: String,
    pub window_title: Option<String>,
    pub domain: Option<String>,
    pub is_afk: bool,
}

/// Payload for inserting a new activity span.
#[derive(Debug, Clone)]
pub struct NewSpan<'a> {
    pub start_ts: i64,
    pub end_ts: i64,
    pub bundle_id: Option<&'a str>,
    pub app_name: &'a str,
    pub window_title: Option<&'a str>,
    pub domain: Option<&'a str>,
    pub is_afk: bool,
}

/// Filter parameters for querying activity spans.
#[derive(Debug, Clone, Default)]
pub struct SpanQuery {
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub include_afk: bool,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

/// Thread-safe SQLite storage wrapper.
#[derive(Clone)]
pub struct Storage {
    conn: Arc<Mutex<Connection>>,
}

impl Storage {
    /// Opens (or creates) the SQLite database at `path` with WAL mode, `0600` permissions, and migrations.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            crate::config::ensure_secure_dir(parent)?;
        }

        let conn = Connection::open(path)?;
        set_file_mode_0600(path)?;

        let storage = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        storage.initialize()?;
        set_file_mode_0600(path)?;
        Ok(storage)
    }

    /// Opens an in-memory SQLite database for unit and integration tests.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        let storage = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        storage.initialize()?;
        Ok(storage)
    }

    fn with_conn<F, T>(&self, f: F) -> Result<T, StorageError>
    where
        F: FnOnce(&mut Connection) -> Result<T, StorageError>,
    {
        let mut guard = self.conn.lock().map_err(|_| StorageError::LockPoisoned)?;
        f(&mut guard)
    }

    fn initialize(&self) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            conn.execute_batch(
                "
                PRAGMA journal_mode = WAL;
                PRAGMA synchronous = NORMAL;
                PRAGMA foreign_keys = ON;
                PRAGMA busy_timeout = 5000;
                ",
            )?;

            conn.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS schema_migrations (
                    version INTEGER PRIMARY KEY,
                    applied_at INTEGER NOT NULL
                );
                ",
            )?;

            let current_version: Option<i64> = conn
                .query_row(
                    "SELECT MAX(version) FROM schema_migrations",
                    [],
                    |row| row.get(0),
                )
                .optional()?
                .flatten();

            if current_version.unwrap_or(0) < 1 {
                let tx = conn.transaction()?;
                tx.execute_batch(
                    "
                    CREATE TABLE IF NOT EXISTS activity_spans (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        start_ts INTEGER NOT NULL,
                        end_ts INTEGER NOT NULL,
                        bundle_id TEXT,
                        app_name TEXT NOT NULL,
                        window_title TEXT,
                        domain TEXT,
                        is_afk INTEGER NOT NULL DEFAULT 0
                    );

                    CREATE INDEX IF NOT EXISTS idx_activity_spans_time
                        ON activity_spans (start_ts, end_ts);

                    CREATE INDEX IF NOT EXISTS idx_activity_spans_app
                        ON activity_spans (app_name, bundle_id);

                    CREATE TABLE IF NOT EXISTS categories (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        name TEXT NOT NULL UNIQUE,
                        productivity_score INTEGER NOT NULL CHECK (productivity_score BETWEEN -2 AND 2),
                        color TEXT
                    );

                    CREATE TABLE IF NOT EXISTS categorization_rules (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
                        priority INTEGER NOT NULL DEFAULT 0,
                        match_field TEXT NOT NULL CHECK (match_field IN ('bundle_id', 'app_name', 'window_title', 'domain')),
                        match_type TEXT NOT NULL CHECK (match_type IN ('exact', 'contains', 'regex')),
                        pattern TEXT NOT NULL
                    );

                    CREATE TABLE IF NOT EXISTS privacy_rules (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        action TEXT NOT NULL CHECK (action IN ('ignore', 'redact_title')),
                        match_field TEXT NOT NULL CHECK (match_field IN ('bundle_id', 'app_name', 'window_title')),
                        match_type TEXT NOT NULL CHECK (match_type IN ('exact', 'contains', 'regex')),
                        pattern TEXT NOT NULL
                    );

                    INSERT INTO schema_migrations (version, applied_at)
                    VALUES (1, strftime('%s', 'now'));
                    ",
                )?;
                tx.commit()?;
            }

            if current_version.unwrap_or(0) < 2 {
                apply_seed_catalog(conn)?;
                conn.execute(
                    "INSERT OR REPLACE INTO schema_migrations (version, applied_at)
                     VALUES (2, strftime('%s', 'now'))",
                    [],
                )?;
            }

            Ok(())
        })
    }

    /// Returns the highest applied schema version.
    pub fn schema_version(&self) -> Result<i64, StorageError> {
        self.with_conn(|conn| {
            let version: Option<i64> = conn
                .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
                    row.get(0)
                })
                .optional()?
                .flatten();
            Ok(version.unwrap_or(0))
        })
    }

    /// Returns the active SQLite `journal_mode`.
    pub fn journal_mode(&self) -> Result<String, StorageError> {
        self.with_conn(|conn| {
            let mode: String = conn.query_row("PRAGMA journal_mode;", [], |row| row.get(0))?;
            Ok(mode)
        })
    }

    /// Inserts a new activity span and returns its generated row ID.
    pub fn insert_span(&self, span: &NewSpan<'_>) -> Result<i64, StorageError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO activity_spans (start_ts, end_ts, bundle_id, app_name, window_title, domain, is_afk)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    span.start_ts,
                    span.end_ts,
                    span.bundle_id,
                    span.app_name,
                    span.window_title,
                    span.domain,
                    i32::from(span.is_afk)
                ],
            )?;
            Ok(conn.last_insert_rowid())
        })
    }

    /// Extends an existing span's `end_ts` in place.
    pub fn extend_span(&self, id: i64, new_end_ts: i64) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            let updated = conn.execute(
                "UPDATE activity_spans SET end_ts = ?1 WHERE id = ?2",
                params![new_end_ts, id],
            )?;
            if updated == 0 {
                return Err(StorageError::NotFound(format!("span {id} not found")));
            }
            Ok(())
        })
    }

    /// Queries activity spans ordered by `start_ts ASC, id ASC`.
    pub fn query_spans(&self, query: &SpanQuery) -> Result<Vec<ActivitySpan>, StorageError> {
        self.with_conn(|conn| {
            let mut sql = String::from(
                "SELECT id, start_ts, end_ts, bundle_id, app_name, window_title, domain, is_afk
                 FROM activity_spans WHERE 1=1",
            );
            let mut param_values: Vec<rusqlite::types::Value> = Vec::new();

            if let Some(from) = query.from {
                sql.push_str(" AND end_ts >= ?");
                param_values.push(from.into());
            }
            if let Some(to) = query.to {
                sql.push_str(" AND start_ts <= ?");
                param_values.push(to.into());
            }
            if !query.include_afk {
                sql.push_str(" AND is_afk = 0");
            }

            sql.push_str(" ORDER BY start_ts ASC, id ASC");

            if let Some(limit) = query.limit {
                sql.push_str(" LIMIT ?");
                param_values.push((limit as i64).into());
                if let Some(offset) = query.offset {
                    sql.push_str(" OFFSET ?");
                    param_values.push((offset as i64).into());
                }
            } else if let Some(offset) = query.offset {
                sql.push_str(" LIMIT -1 OFFSET ?");
                param_values.push((offset as i64).into());
            }

            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(param_values), |row| {
                Ok(ActivitySpan {
                    id: row.get(0)?,
                    start_ts: row.get(1)?,
                    end_ts: row.get(2)?,
                    bundle_id: row.get(3)?,
                    app_name: row.get(4)?,
                    window_title: row.get(5)?,
                    domain: row.get(6)?,
                    is_afk: row.get::<_, i32>(7)? != 0,
                })
            })?;

            let mut spans = Vec::new();
            for row in rows {
                spans.push(row?);
            }
            Ok(spans)
        })
    }

    /// Lists all categories ordered by name.
    pub fn list_categories(&self) -> Result<Vec<Category>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, productivity_score, color FROM categories ORDER BY id ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(Category {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    productivity_score: row.get(2)?,
                    color: row.get(3)?,
                })
            })?;
            let mut items = Vec::new();
            for row in rows {
                items.push(row?);
            }
            Ok(items)
        })
    }

    /// Creates a new category.
    pub fn create_category(&self, input: &NewCategory) -> Result<Category, StorageError> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(StorageError::InvalidInput(
                "category name must not be empty".to_string(),
            ));
        }
        validate_productivity_score(input.productivity_score)?;

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO categories (name, productivity_score, color) VALUES (?1, ?2, ?3)",
                params![name, input.productivity_score, input.color],
            )?;
            let id = conn.last_insert_rowid();
            Ok(Category {
                id,
                name: name.to_string(),
                productivity_score: input.productivity_score,
                color: input.color.clone(),
            })
        })
    }

    /// Updates an existing category.
    pub fn update_category(&self, id: i64, input: &NewCategory) -> Result<Category, StorageError> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(StorageError::InvalidInput(
                "category name must not be empty".to_string(),
            ));
        }
        validate_productivity_score(input.productivity_score)?;

        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE categories SET name = ?1, productivity_score = ?2, color = ?3 WHERE id = ?4",
                params![name, input.productivity_score, input.color, id],
            )?;
            if changed == 0 {
                return Err(StorageError::NotFound(format!("category {id} not found")));
            }
            Ok(Category {
                id,
                name: name.to_string(),
                productivity_score: input.productivity_score,
                color: input.color.clone(),
            })
        })
    }

    /// Deletes a category by ID.
    pub fn delete_category(&self, id: i64) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            let changed = conn.execute("DELETE FROM categories WHERE id = ?1", params![id])?;
            if changed == 0 {
                return Err(StorageError::NotFound(format!("category {id} not found")));
            }
            Ok(())
        })
    }

    /// Lists all categorization rules ordered by `priority DESC, id ASC`.
    pub fn list_categorization_rules(&self) -> Result<Vec<CategorizationRule>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, category_id, priority, match_field, match_type, pattern
                 FROM categorization_rules
                 ORDER BY priority DESC, id ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                let field_str: String = row.get(3)?;
                let type_str: String = row.get(4)?;
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i32>(2)?,
                    field_str,
                    type_str,
                    row.get::<_, String>(5)?,
                ))
            })?;

            let mut rules = Vec::new();
            for row in rows {
                let (id, category_id, priority, field_str, type_str, pattern) = row?;
                rules.push(CategorizationRule {
                    id,
                    category_id,
                    priority,
                    match_field: MatchField::parse(&field_str)?,
                    match_type: MatchType::parse(&type_str)?,
                    pattern,
                });
            }
            Ok(rules)
        })
    }

    /// Creates a new categorization rule.
    pub fn create_categorization_rule(
        &self,
        input: &NewCategorizationRule,
    ) -> Result<CategorizationRule, StorageError> {
        validate_pattern(&input.match_type, &input.pattern)?;

        self.with_conn(|conn| {
            let exists: Option<i64> = conn
                .query_row(
                    "SELECT id FROM categories WHERE id = ?1",
                    params![input.category_id],
                    |row| row.get(0),
                )
                .optional()?;
            if exists.is_none() {
                return Err(StorageError::NotFound(format!(
                    "category {} not found",
                    input.category_id
                )));
            }

            conn.execute(
                "INSERT INTO categorization_rules (category_id, priority, match_field, match_type, pattern)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    input.category_id,
                    input.priority,
                    input.match_field.as_str(),
                    input.match_type.as_str(),
                    input.pattern
                ],
            )?;
            let id = conn.last_insert_rowid();
            Ok(CategorizationRule {
                id,
                category_id: input.category_id,
                priority: input.priority,
                match_field: input.match_field.clone(),
                match_type: input.match_type.clone(),
                pattern: input.pattern.clone(),
            })
        })
    }

    /// Updates an existing categorization rule.
    pub fn update_categorization_rule(
        &self,
        id: i64,
        input: &NewCategorizationRule,
    ) -> Result<CategorizationRule, StorageError> {
        validate_pattern(&input.match_type, &input.pattern)?;

        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE categorization_rules
                 SET category_id = ?1, priority = ?2, match_field = ?3, match_type = ?4, pattern = ?5
                 WHERE id = ?6",
                params![
                    input.category_id,
                    input.priority,
                    input.match_field.as_str(),
                    input.match_type.as_str(),
                    input.pattern,
                    id
                ],
            )?;
            if changed == 0 {
                return Err(StorageError::NotFound(format!(
                    "categorization rule {id} not found"
                )));
            }
            Ok(CategorizationRule {
                id,
                category_id: input.category_id,
                priority: input.priority,
                match_field: input.match_field.clone(),
                match_type: input.match_type.clone(),
                pattern: input.pattern.clone(),
            })
        })
    }

    /// Deletes a categorization rule by ID.
    pub fn delete_categorization_rule(&self, id: i64) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            let changed = conn.execute(
                "DELETE FROM categorization_rules WHERE id = ?1",
                params![id],
            )?;
            if changed == 0 {
                return Err(StorageError::NotFound(format!(
                    "categorization rule {id} not found"
                )));
            }
            Ok(())
        })
    }

    /// Lists all privacy rules.
    pub fn list_privacy_rules(&self) -> Result<Vec<PrivacyRule>, StorageError> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, action, match_field, match_type, pattern FROM privacy_rules ORDER BY id ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })?;

            let mut rules = Vec::new();
            for row in rows {
                let (id, action_str, field_str, type_str, pattern) = row?;
                rules.push(PrivacyRule {
                    id,
                    action: PrivacyAction::parse(&action_str)?,
                    match_field: MatchField::parse(&field_str)?,
                    match_type: MatchType::parse(&type_str)?,
                    pattern,
                });
            }
            Ok(rules)
        })
    }

    /// Creates a new privacy rule.
    pub fn create_privacy_rule(&self, input: &NewPrivacyRule) -> Result<PrivacyRule, StorageError> {
        if input.match_field == MatchField::Domain {
            return Err(StorageError::InvalidInput(
                "privacy rules support bundle_id, app_name, or window_title".to_string(),
            ));
        }
        validate_pattern(&input.match_type, &input.pattern)?;

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO privacy_rules (action, match_field, match_type, pattern)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    input.action.as_str(),
                    input.match_field.as_str(),
                    input.match_type.as_str(),
                    input.pattern
                ],
            )?;
            let id = conn.last_insert_rowid();
            Ok(PrivacyRule {
                id,
                action: input.action.clone(),
                match_field: input.match_field.clone(),
                match_type: input.match_type.clone(),
                pattern: input.pattern.clone(),
            })
        })
    }

    /// Updates an existing privacy rule.
    pub fn update_privacy_rule(
        &self,
        id: i64,
        input: &NewPrivacyRule,
    ) -> Result<PrivacyRule, StorageError> {
        if input.match_field == MatchField::Domain {
            return Err(StorageError::InvalidInput(
                "privacy rules support bundle_id, app_name, or window_title".to_string(),
            ));
        }
        validate_pattern(&input.match_type, &input.pattern)?;

        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE privacy_rules
                 SET action = ?1, match_field = ?2, match_type = ?3, pattern = ?4
                 WHERE id = ?5",
                params![
                    input.action.as_str(),
                    input.match_field.as_str(),
                    input.match_type.as_str(),
                    input.pattern,
                    id
                ],
            )?;
            if changed == 0 {
                return Err(StorageError::NotFound(format!(
                    "privacy rule {id} not found"
                )));
            }
            Ok(PrivacyRule {
                id,
                action: input.action.clone(),
                match_field: input.match_field.clone(),
                match_type: input.match_type.clone(),
                pattern: input.pattern.clone(),
            })
        })
    }

    /// Deletes a privacy rule by ID.
    pub fn delete_privacy_rule(&self, id: i64) -> Result<(), StorageError> {
        self.with_conn(|conn| {
            let changed = conn.execute("DELETE FROM privacy_rules WHERE id = ?1", params![id])?;
            if changed == 0 {
                return Err(StorageError::NotFound(format!(
                    "privacy rule {id} not found"
                )));
            }
            Ok(())
        })
    }
}

fn apply_seed_catalog(conn: &mut Connection) -> Result<(), StorageError> {
    enum Section {
        None,
        Categories,
        Rules,
        Privacy,
    }

    let tx = conn.transaction()?;
    let mut section = Section::None;

    for raw_line in SEED_CATALOG_TSV.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line {
            "[categories]" => {
                section = Section::Categories;
                continue;
            }
            "[rules]" => {
                section = Section::Rules;
                continue;
            }
            "[privacy]" => {
                section = Section::Privacy;
                continue;
            }
            _ => {}
        }

        let cols: Vec<&str> = line.split('\t').collect();
        match section {
            Section::None => {}
            Section::Categories => {
                if cols.len() >= 3 {
                    let name = cols[0];
                    let score: i32 = cols[1].parse().map_err(|_| {
                        StorageError::InvalidInput(format!("invalid seed score for {name}"))
                    })?;
                    let color = cols[2];
                    tx.execute(
                        "INSERT OR IGNORE INTO categories (name, productivity_score, color)
                         VALUES (?1, ?2, ?3)",
                        params![name, score, color],
                    )?;
                }
            }
            Section::Rules => {
                if cols.len() >= 5 {
                    let category_name = cols[0];
                    let priority: i32 = cols[1].parse().map_err(|_| {
                        StorageError::InvalidInput(format!(
                            "invalid seed priority for {category_name}"
                        ))
                    })?;
                    let match_field = cols[2];
                    let match_type = cols[3];
                    let pattern = cols[4];

                    let cat_id: Option<i64> = tx
                        .query_row(
                            "SELECT id FROM categories WHERE name = ?1",
                            params![category_name],
                            |row| row.get(0),
                        )
                        .optional()?;

                    if let Some(category_id) = cat_id {
                        let exists: Option<i64> = tx
                            .query_row(
                                "SELECT id FROM categorization_rules
                                 WHERE match_field = ?1 AND match_type = ?2 AND pattern = ?3
                                 LIMIT 1",
                                params![match_field, match_type, pattern],
                                |row| row.get(0),
                            )
                            .optional()?;

                        if exists.is_none() {
                            tx.execute(
                                "INSERT INTO categorization_rules
                                 (category_id, priority, match_field, match_type, pattern)
                                 VALUES (?1, ?2, ?3, ?4, ?5)",
                                params![category_id, priority, match_field, match_type, pattern],
                            )?;
                        }
                    }
                }
            }
            Section::Privacy => {
                if cols.len() >= 4 {
                    let action = cols[0];
                    let match_field = cols[1];
                    let match_type = cols[2];
                    let pattern = cols[3];

                    let exists: Option<i64> = tx
                        .query_row(
                            "SELECT id FROM privacy_rules
                             WHERE action = ?1 AND match_field = ?2 AND match_type = ?3 AND pattern = ?4
                             LIMIT 1",
                            params![action, match_field, match_type, pattern],
                            |row| row.get(0),
                        )
                        .optional()?;

                    if exists.is_none() {
                        tx.execute(
                            "INSERT INTO privacy_rules (action, match_field, match_type, pattern)
                             VALUES (?1, ?2, ?3, ?4)",
                            params![action, match_field, match_type, pattern],
                        )?;
                    }
                }
            }
        }
    }

    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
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

        // Re-applying seed catalog should not duplicate categories or rules
        storage
            .with_conn(apply_seed_catalog)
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
}
