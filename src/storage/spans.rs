use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::error::StorageError;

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
    pub descending: bool,
}

pub(super) fn insert_span(conn: &Connection, span: &NewSpan<'_>) -> Result<i64, StorageError> {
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
}

pub(super) fn extend_span(conn: &Connection, id: i64, new_end_ts: i64) -> Result<(), StorageError> {
    let updated = conn.execute(
        "UPDATE activity_spans SET end_ts = ?1 WHERE id = ?2",
        params![new_end_ts, id],
    )?;
    if updated == 0 {
        return Err(StorageError::NotFound(format!("span {id} not found")));
    }
    Ok(())
}

pub(super) fn query_spans(
    conn: &Connection,
    query: &SpanQuery,
) -> Result<Vec<ActivitySpan>, StorageError> {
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

    if query.descending {
        sql.push_str(" ORDER BY start_ts DESC, id DESC");
    } else {
        sql.push_str(" ORDER BY start_ts ASC, id ASC");
    }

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
}
