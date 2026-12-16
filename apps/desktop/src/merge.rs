use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TimelineEntry {
    pub id: i64,
    pub start_ts: i64,
    pub end_ts: i64,
    pub duration_secs: i64,
    pub app_name: String,
    #[serde(default)]
    pub window_title: Option<String>,
    #[serde(default)]
    pub bundle_id: Option<String>,
    #[serde(default)]
    pub category_name: String,
    #[serde(default)]
    pub category_color: Option<String>,
    #[serde(default)]
    pub productivity_score: i32,
    #[serde(default)]
    pub is_afk: bool,
    #[serde(default)]
    pub is_manual: bool,
}

/// Filter first, then merge adjacent identical spans. Matches the macOS query order.
pub fn filter_timeline(
    entries: &[TimelineEntry],
    include_afk: bool,
    category: Option<&str>,
    search: Option<&str>,
) -> Vec<TimelineEntry> {
    let needle = search
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_lowercase());
    let filtered = entries.iter().filter(|entry| {
        if !include_afk && entry.is_afk {
            return false;
        }
        if let Some(wanted) = category.map(str::trim).filter(|value| !value.is_empty()) {
            if entry.category_name != wanted {
                return false;
            }
        }
        if let Some(needle) = &needle {
            let hay = format!(
                "{} {} {}",
                entry.app_name,
                entry.window_title.as_deref().unwrap_or(""),
                entry.category_name
            )
            .to_ascii_lowercase();
            if !hay.contains(needle) {
                return false;
            }
        }
        true
    });
    merge_sequential(filtered.cloned())
}

pub fn merge_sequential(entries: impl IntoIterator<Item = TimelineEntry>) -> Vec<TimelineEntry> {
    let mut sorted: Vec<_> = entries.into_iter().collect();
    sorted.sort_by_key(|entry| entry.start_ts);
    let mut merged: Vec<TimelineEntry> = Vec::new();
    for entry in sorted {
        if let Some(previous) = merged.last_mut() {
            let same = previous.app_name == entry.app_name
                && previous.category_name == entry.category_name
                && previous.is_afk == entry.is_afk
                && previous.bundle_id == entry.bundle_id
                && entry.start_ts <= previous.end_ts;
            if same {
                previous.end_ts = previous.end_ts.max(entry.end_ts);
                previous.duration_secs = previous.end_ts.saturating_sub(previous.start_ts);
                continue;
            }
        }
        merged.push(entry);
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(start: i64, end: i64, app: &str, category: &str, afk: bool) -> TimelineEntry {
        TimelineEntry {
            id: start,
            start_ts: start,
            end_ts: end,
            duration_secs: end - start,
            app_name: app.to_string(),
            window_title: None,
            bundle_id: Some(format!("{app}.desktop")),
            category_name: category.to_string(),
            productivity_score: 0,
            category_color: None,
            is_afk: afk,
            is_manual: false,
        }
    }

    #[test]
    fn adjacent_spans_merge_and_afk_can_be_dropped() {
        let rows = vec![
            entry(0, 10, "Code", "Dev", false),
            entry(10, 25, "Code", "Dev", false),
            entry(25, 40, "Mail", "Chat", false),
            entry(40, 50, "Code", "Dev", true),
        ];
        let merged = filter_timeline(&rows, false, None, None);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].app_name, "Code");
        assert_eq!(merged[0].duration_secs, 25);
        assert_eq!(merged[1].app_name, "Mail");
    }

    #[test]
    fn search_matches_app_or_title_before_merge() {
        let mut titled = entry(0, 5, "Code", "Dev", false);
        titled.window_title = Some("invoice.rs".into());
        let rows = vec![titled, entry(5, 8, "Code", "Dev", false)];
        let merged = filter_timeline(&rows, true, None, Some("invoice"));
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].duration_secs, 5);
    }
}
