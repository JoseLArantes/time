mod manual_entries;
mod migrations;
mod rules;
mod seed;
mod spans;

use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};

use rusqlite::{Connection, OptionalExtension};

use crate::config::set_file_mode_0600;
use crate::error::StorageError;
use crate::rules::{
    CategorizationRule, Category, NewCategorizationRule, NewCategory, NewPrivacyRule, PrivacyRule,
};

pub use manual_entries::ManualEntry;
pub use spans::{ActivitySpan, NewSpan, SpanQuery};

/// Current database schema version.
pub const LATEST_SCHEMA_VERSION: i64 = 3;

/// Thread-safe SQLite storage facade with write-invalidated privacy rule caching.
#[derive(Clone)]
pub struct Storage {
    conn: Arc<Mutex<Connection>>,
    privacy_rules_cache: Arc<RwLock<Option<Vec<PrivacyRule>>>>,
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
            privacy_rules_cache: Arc::new(RwLock::new(None)),
        };
        storage.with_conn(migrations::initialize)?;
        set_file_mode_0600(path)?;
        Ok(storage)
    }

    /// Opens an in-memory SQLite database for unit and integration tests.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        let storage = Self {
            conn: Arc::new(Mutex::new(conn)),
            privacy_rules_cache: Arc::new(RwLock::new(None)),
        };
        storage.with_conn(migrations::initialize)?;
        Ok(storage)
    }

    fn with_conn<F, T>(&self, f: F) -> Result<T, StorageError>
    where
        F: FnOnce(&mut Connection) -> Result<T, StorageError>,
    {
        let mut guard = self.conn.lock().map_err(|_| StorageError::LockPoisoned)?;
        f(&mut guard)
    }

    fn invalidate_privacy_cache(&self) -> Result<(), StorageError> {
        let mut guard = self
            .privacy_rules_cache
            .write()
            .map_err(|_| StorageError::LockPoisoned)?;
        *guard = None;
        Ok(())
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
        self.with_conn(|conn| spans::insert_span(conn, span))
    }

    /// Extends an existing span's `end_ts` in place.
    pub fn extend_span(&self, id: i64, new_end_ts: i64) -> Result<(), StorageError> {
        self.with_conn(|conn| spans::extend_span(conn, id, new_end_ts))
    }

    /// Queries activity spans ordered by `start_ts ASC, id ASC` (or `DESC` when `descending = true`).
    pub fn query_spans(&self, query: &SpanQuery) -> Result<Vec<ActivitySpan>, StorageError> {
        self.with_conn(|conn| spans::query_spans(conn, query))
    }

    /// Lists all categories ordered by ID.
    pub fn list_categories(&self) -> Result<Vec<Category>, StorageError> {
        self.with_conn(|conn| rules::list_categories(conn))
    }

    /// Creates a new category.
    pub fn create_category(&self, input: &NewCategory) -> Result<Category, StorageError> {
        self.with_conn(|conn| rules::create_category(conn, input))
    }

    /// Updates an existing category.
    pub fn update_category(&self, id: i64, input: &NewCategory) -> Result<Category, StorageError> {
        self.with_conn(|conn| rules::update_category(conn, id, input))
    }

    /// Deletes a category by ID.
    pub fn delete_category(&self, id: i64) -> Result<(), StorageError> {
        self.with_conn(|conn| rules::delete_category(conn, id))
    }

    /// Lists all categorization rules ordered by `priority DESC, id ASC`.
    pub fn list_categorization_rules(&self) -> Result<Vec<CategorizationRule>, StorageError> {
        self.with_conn(|conn| rules::list_categorization_rules(conn))
    }

    /// Creates a new categorization rule.
    pub fn create_categorization_rule(
        &self,
        input: &NewCategorizationRule,
    ) -> Result<CategorizationRule, StorageError> {
        self.with_conn(|conn| rules::create_categorization_rule(conn, input))
    }

    /// Updates an existing categorization rule.
    pub fn update_categorization_rule(
        &self,
        id: i64,
        input: &NewCategorizationRule,
    ) -> Result<CategorizationRule, StorageError> {
        self.with_conn(|conn| rules::update_categorization_rule(conn, id, input))
    }

    /// Deletes a categorization rule by ID.
    pub fn delete_categorization_rule(&self, id: i64) -> Result<(), StorageError> {
        self.with_conn(|conn| rules::delete_categorization_rule(conn, id))
    }

    /// Lists all privacy rules, serving from an in-memory write-invalidated cache when warm.
    pub fn list_privacy_rules(&self) -> Result<Vec<PrivacyRule>, StorageError> {
        {
            let guard = self
                .privacy_rules_cache
                .read()
                .map_err(|_| StorageError::LockPoisoned)?;
            if let Some(cached) = guard.as_ref() {
                return Ok(cached.clone());
            }
        }

        let fresh = self.with_conn(|conn| rules::list_privacy_rules(conn))?;
        let mut guard = self
            .privacy_rules_cache
            .write()
            .map_err(|_| StorageError::LockPoisoned)?;
        *guard = Some(fresh.clone());
        Ok(fresh)
    }

    /// Creates a new privacy rule and invalidates the privacy rule cache.
    pub fn create_privacy_rule(&self, input: &NewPrivacyRule) -> Result<PrivacyRule, StorageError> {
        let created = self.with_conn(|conn| rules::create_privacy_rule(conn, input))?;
        self.invalidate_privacy_cache()?;
        Ok(created)
    }

    /// Updates an existing privacy rule and invalidates the privacy rule cache.
    pub fn update_privacy_rule(
        &self,
        id: i64,
        input: &NewPrivacyRule,
    ) -> Result<PrivacyRule, StorageError> {
        let updated = self.with_conn(|conn| rules::update_privacy_rule(conn, id, input))?;
        self.invalidate_privacy_cache()?;
        Ok(updated)
    }

    /// Deletes a privacy rule by ID and invalidates the privacy rule cache.
    pub fn delete_privacy_rule(&self, id: i64) -> Result<(), StorageError> {
        self.with_conn(|conn| rules::delete_privacy_rule(conn, id))?;
        self.invalidate_privacy_cache()?;
        Ok(())
    }

    /// Returns the currently running manual timer entry (`end_ts IS NULL`), if any.
    pub fn get_active_manual_entry(
        &self,
        now_ts: i64,
    ) -> Result<Option<ManualEntry>, StorageError> {
        self.with_conn(|conn| manual_entries::get_active_manual_entry(conn, now_ts))
    }

    /// Starts a new manual timer, stopping any currently running timer at `now_ts`.
    pub fn start_manual_timer(
        &self,
        description: &str,
        category_id: Option<i64>,
        now_ts: i64,
    ) -> Result<ManualEntry, StorageError> {
        self.with_conn(|conn| {
            manual_entries::start_manual_timer(conn, description, category_id, now_ts)
        })
    }

    /// Stops the currently running manual timer (if any) at `now_ts`.
    pub fn stop_manual_timer(&self, now_ts: i64) -> Result<Option<ManualEntry>, StorageError> {
        self.with_conn(|conn| manual_entries::stop_manual_timer(conn, now_ts))
    }

    /// Creates a completed manual time entry.
    pub fn create_manual_entry(
        &self,
        description: &str,
        category_id: Option<i64>,
        start_ts: i64,
        end_ts: i64,
        now_ts: i64,
    ) -> Result<ManualEntry, StorageError> {
        self.with_conn(|conn| {
            manual_entries::create_manual_entry(
                conn,
                description,
                category_id,
                start_ts,
                end_ts,
                now_ts,
            )
        })
    }

    /// Updates an existing manual entry's description, category, or timestamps.
    pub fn update_manual_entry(
        &self,
        id: i64,
        description: &str,
        category_id: Option<i64>,
        start_ts: Option<i64>,
        end_ts: Option<i64>,
        now_ts: i64,
    ) -> Result<ManualEntry, StorageError> {
        self.with_conn(|conn| {
            manual_entries::update_manual_entry(
                conn,
                id,
                description,
                category_id,
                start_ts,
                end_ts,
                now_ts,
            )
        })
    }

    /// Deletes a manual entry by ID.
    pub fn delete_manual_entry(&self, id: i64) -> Result<(), StorageError> {
        self.with_conn(|conn| manual_entries::delete_manual_entry(conn, id))
    }

    /// Lists completed and running manual entries ordered newest-first.
    pub fn list_manual_entries(
        &self,
        from: Option<i64>,
        to: Option<i64>,
        limit: Option<usize>,
        now_ts: i64,
    ) -> Result<Vec<ManualEntry>, StorageError> {
        self.with_conn(|conn| manual_entries::list_manual_entries(conn, from, to, limit, now_ts))
    }
}

#[cfg(test)]
mod tests;
