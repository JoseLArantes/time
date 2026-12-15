use rusqlite::{Connection, OptionalExtension};

use crate::error::StorageError;

use super::seed::apply_seed_catalog;

pub(super) fn initialize(conn: &mut Connection) -> Result<(), StorageError> {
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
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
            row.get(0)
        })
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

    if current_version.unwrap_or(0) < 3 {
        let tx = conn.transaction()?;
        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS manual_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                description TEXT NOT NULL DEFAULT '',
                category_id INTEGER REFERENCES categories(id) ON DELETE SET NULL,
                start_ts INTEGER NOT NULL,
                end_ts INTEGER
            );

            CREATE INDEX IF NOT EXISTS idx_manual_entries_time
                ON manual_entries (start_ts DESC);

            INSERT OR REPLACE INTO schema_migrations (version, applied_at)
            VALUES (3, strftime('%s', 'now'));
            ",
        )?;
        tx.commit()?;
    }

    Ok(())
}
