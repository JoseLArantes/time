use rusqlite::{params, Connection, OptionalExtension};

use crate::error::StorageError;

const SEED_CATALOG_TSV: &str = include_str!("seed_catalog.tsv");

pub(super) fn apply_seed_catalog(conn: &mut Connection) -> Result<(), StorageError> {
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
