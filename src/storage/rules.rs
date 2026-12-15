use rusqlite::{params, Connection, OptionalExtension};

use crate::error::StorageError;
use crate::rules::{
    validate_pattern, validate_productivity_score, CategorizationRule, Category, MatchField,
    MatchType, NewCategorizationRule, NewCategory, NewPrivacyRule, PrivacyAction, PrivacyRule,
};

pub(super) fn list_categories(conn: &Connection) -> Result<Vec<Category>, StorageError> {
    let mut stmt =
        conn.prepare("SELECT id, name, productivity_score, color FROM categories ORDER BY id ASC")?;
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
}

pub(super) fn create_category(
    conn: &Connection,
    input: &NewCategory,
) -> Result<Category, StorageError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(StorageError::InvalidInput(
            "category name must not be empty".to_string(),
        ));
    }
    validate_productivity_score(input.productivity_score)?;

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
}

pub(super) fn update_category(
    conn: &Connection,
    id: i64,
    input: &NewCategory,
) -> Result<Category, StorageError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(StorageError::InvalidInput(
            "category name must not be empty".to_string(),
        ));
    }
    validate_productivity_score(input.productivity_score)?;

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
}

pub(super) fn delete_category(conn: &Connection, id: i64) -> Result<(), StorageError> {
    let changed = conn.execute("DELETE FROM categories WHERE id = ?1", params![id])?;
    if changed == 0 {
        return Err(StorageError::NotFound(format!("category {id} not found")));
    }
    Ok(())
}

pub(super) fn list_categorization_rules(
    conn: &Connection,
) -> Result<Vec<CategorizationRule>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT id, category_id, priority, match_field, match_type, pattern
         FROM categorization_rules
         ORDER BY priority DESC, id ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i32>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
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
}

pub(super) fn create_categorization_rule(
    conn: &Connection,
    input: &NewCategorizationRule,
) -> Result<CategorizationRule, StorageError> {
    validate_pattern(&input.match_type, &input.pattern)?;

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
}

pub(super) fn update_categorization_rule(
    conn: &Connection,
    id: i64,
    input: &NewCategorizationRule,
) -> Result<CategorizationRule, StorageError> {
    validate_pattern(&input.match_type, &input.pattern)?;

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
}

pub(super) fn delete_categorization_rule(conn: &Connection, id: i64) -> Result<(), StorageError> {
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
}

pub(super) fn validate_privacy_input(input: &NewPrivacyRule) -> Result<(), StorageError> {
    if input.match_field == MatchField::Domain {
        return Err(StorageError::InvalidInput(
            "privacy rules support bundle_id, app_name, or window_title".to_string(),
        ));
    }
    validate_pattern(&input.match_type, &input.pattern)?;
    Ok(())
}

pub(super) fn list_privacy_rules(conn: &Connection) -> Result<Vec<PrivacyRule>, StorageError> {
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
}

pub(super) fn create_privacy_rule(
    conn: &Connection,
    input: &NewPrivacyRule,
) -> Result<PrivacyRule, StorageError> {
    validate_privacy_input(input)?;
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
}

pub(super) fn update_privacy_rule(
    conn: &Connection,
    id: i64,
    input: &NewPrivacyRule,
) -> Result<PrivacyRule, StorageError> {
    validate_privacy_input(input)?;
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
}

pub(super) fn delete_privacy_rule(conn: &Connection, id: i64) -> Result<(), StorageError> {
    let changed = conn.execute("DELETE FROM privacy_rules WHERE id = ?1", params![id])?;
    if changed == 0 {
        return Err(StorageError::NotFound(format!(
            "privacy rule {id} not found"
        )));
    }
    Ok(())
}
