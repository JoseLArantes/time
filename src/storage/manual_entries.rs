use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::StorageError;

/// User-started manual time tracking entry (Toggl-style).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManualEntry {
    pub id: i64,
    pub description: String,
    pub category_id: Option<i64>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
    pub start_ts: i64,
    pub end_ts: Option<i64>,
    pub duration_secs: i64,
}

pub(super) fn get_active_manual_entry(
    conn: &Connection,
    now_ts: i64,
) -> Result<Option<ManualEntry>, StorageError> {
    fetch_active_manual_entry(conn, now_ts)
}

pub(super) fn start_manual_timer(
    conn: &mut Connection,
    description: &str,
    category_id: Option<i64>,
    now_ts: i64,
) -> Result<ManualEntry, StorageError> {
    let desc = description.trim().to_string();
    if let Some(cat_id) = category_id {
        ensure_category_exists(conn, cat_id)?;
    }

    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE manual_entries SET end_ts = MAX(start_ts, ?1) WHERE end_ts IS NULL",
        params![now_ts],
    )?;
    tx.execute(
        "INSERT INTO manual_entries (description, category_id, start_ts, end_ts)
         VALUES (?1, ?2, ?3, NULL)",
        params![desc, category_id, now_ts],
    )?;
    let id = tx.last_insert_rowid();
    tx.commit()?;

    fetch_manual_entry_by_id(conn, id, now_ts)?
        .ok_or_else(|| StorageError::NotFound(format!("manual entry {id} not found")))
}

pub(super) fn stop_manual_timer(
    conn: &Connection,
    now_ts: i64,
) -> Result<Option<ManualEntry>, StorageError> {
    let active_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM manual_entries WHERE end_ts IS NULL ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?;

    let Some(id) = active_id else {
        return Ok(None);
    };

    conn.execute(
        "UPDATE manual_entries SET end_ts = MAX(start_ts, ?1) WHERE id = ?2",
        params![now_ts, id],
    )?;

    fetch_manual_entry_by_id(conn, id, now_ts)
}

pub(super) fn create_manual_entry(
    conn: &Connection,
    description: &str,
    category_id: Option<i64>,
    start_ts: i64,
    end_ts: i64,
    now_ts: i64,
) -> Result<ManualEntry, StorageError> {
    if end_ts < start_ts {
        return Err(StorageError::InvalidInput(
            "end_ts must be greater than or equal to start_ts".to_string(),
        ));
    }
    let desc = description.trim().to_string();
    if let Some(cat_id) = category_id {
        ensure_category_exists(conn, cat_id)?;
    }

    conn.execute(
        "INSERT INTO manual_entries (description, category_id, start_ts, end_ts)
         VALUES (?1, ?2, ?3, ?4)",
        params![desc, category_id, start_ts, end_ts],
    )?;
    let id = conn.last_insert_rowid();
    fetch_manual_entry_by_id(conn, id, now_ts)?
        .ok_or_else(|| StorageError::NotFound(format!("manual entry {id} not found")))
}

pub(super) fn update_manual_entry(
    conn: &Connection,
    id: i64,
    description: &str,
    category_id: Option<i64>,
    start_ts: Option<i64>,
    end_ts: Option<i64>,
    now_ts: i64,
) -> Result<ManualEntry, StorageError> {
    let desc = description.trim().to_string();
    let existing = fetch_manual_entry_by_id(conn, id, now_ts)?
        .ok_or_else(|| StorageError::NotFound(format!("manual entry {id} not found")))?;

    if let Some(cat_id) = category_id {
        ensure_category_exists(conn, cat_id)?;
    }

    let next_start = start_ts.unwrap_or(existing.start_ts);
    let next_end = end_ts.or(existing.end_ts);
    if let Some(end) = next_end {
        if end < next_start {
            return Err(StorageError::InvalidInput(
                "end_ts must be greater than or equal to start_ts".to_string(),
            ));
        }
    }

    conn.execute(
        "UPDATE manual_entries
         SET description = ?1, category_id = ?2, start_ts = ?3, end_ts = ?4
         WHERE id = ?5",
        params![desc, category_id, next_start, next_end, id],
    )?;

    fetch_manual_entry_by_id(conn, id, now_ts)?
        .ok_or_else(|| StorageError::NotFound(format!("manual entry {id} not found")))
}

pub(super) fn delete_manual_entry(conn: &Connection, id: i64) -> Result<(), StorageError> {
    let changed = conn.execute("DELETE FROM manual_entries WHERE id = ?1", params![id])?;
    if changed == 0 {
        return Err(StorageError::NotFound(format!(
            "manual entry {id} not found"
        )));
    }
    Ok(())
}

pub(super) fn list_manual_entries(
    conn: &Connection,
    from: Option<i64>,
    to: Option<i64>,
    limit: Option<usize>,
    now_ts: i64,
) -> Result<Vec<ManualEntry>, StorageError> {
    let mut sql = String::from(
        "SELECT m.id, m.description, m.category_id, c.name, c.color, m.start_ts, m.end_ts
         FROM manual_entries m
         LEFT JOIN categories c ON c.id = m.category_id
         WHERE 1=1",
    );
    let mut param_values: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(f) = from {
        sql.push_str(" AND (m.end_ts IS NULL OR m.end_ts >= ?)");
        param_values.push(f.into());
    }
    if let Some(t) = to {
        sql.push_str(" AND m.start_ts <= ?");
        param_values.push(t.into());
    }

    sql.push_str(" ORDER BY m.start_ts DESC, m.id DESC");

    if let Some(lim) = limit {
        sql.push_str(" LIMIT ?");
        param_values.push((lim as i64).into());
    }

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(param_values), |row| {
        map_manual_entry_row(row, now_ts)
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn ensure_category_exists(conn: &Connection, cat_id: i64) -> Result<(), StorageError> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT id FROM categories WHERE id = ?1",
            params![cat_id],
            |row| row.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(StorageError::NotFound(format!(
            "category {cat_id} not found"
        )));
    }
    Ok(())
}

fn map_manual_entry_row(row: &rusqlite::Row<'_>, now_ts: i64) -> rusqlite::Result<ManualEntry> {
    let start_ts: i64 = row.get(5)?;
    let end_ts: Option<i64> = row.get(6)?;
    let duration_secs = (end_ts.unwrap_or(now_ts) - start_ts).max(0);
    Ok(ManualEntry {
        id: row.get(0)?,
        description: row.get(1)?,
        category_id: row.get(2)?,
        category_name: row.get(3)?,
        category_color: row.get(4)?,
        start_ts,
        end_ts,
        duration_secs,
    })
}

fn fetch_manual_entry_by_id(
    conn: &Connection,
    id: i64,
    now_ts: i64,
) -> Result<Option<ManualEntry>, StorageError> {
    conn.query_row(
        "SELECT m.id, m.description, m.category_id, c.name, c.color, m.start_ts, m.end_ts
         FROM manual_entries m
         LEFT JOIN categories c ON c.id = m.category_id
         WHERE m.id = ?1",
        params![id],
        |row| map_manual_entry_row(row, now_ts),
    )
    .optional()
    .map_err(StorageError::from)
}

fn fetch_active_manual_entry(
    conn: &Connection,
    now_ts: i64,
) -> Result<Option<ManualEntry>, StorageError> {
    conn.query_row(
        "SELECT m.id, m.description, m.category_id, c.name, c.color, m.start_ts, m.end_ts
         FROM manual_entries m
         LEFT JOIN categories c ON c.id = m.category_id
         WHERE m.end_ts IS NULL
         ORDER BY m.id DESC
         LIMIT 1",
        [],
        |row| map_manual_entry_row(row, now_ts),
    )
    .optional()
    .map_err(StorageError::from)
}
