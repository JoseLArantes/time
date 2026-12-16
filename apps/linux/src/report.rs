use chrono::{TimeZone, Utc};
use serde::Serialize;

use crate::merge::TimelineEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportSource {
    Manual,
    Automatic,
    Combined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupBy {
    Category,
    Day,
    App,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundingPolicy {
    Exact,
    Up5m,
    Up6m,
    Up15m,
    Nearest15m,
}

impl RoundingPolicy {
    pub fn apply(self, seconds: i64) -> i64 {
        if seconds <= 0 {
            return 0;
        }
        match self {
            RoundingPolicy::Exact => seconds,
            RoundingPolicy::Up5m => ((seconds + 299) / 300) * 300,
            RoundingPolicy::Up6m => ((seconds + 359) / 360) * 360,
            RoundingPolicy::Up15m => ((seconds + 899) / 900) * 900,
            RoundingPolicy::Nearest15m => ((seconds + 450) / 900) * 900,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReportRow {
    pub label: String,
    pub seconds: i64,
    pub rounded_seconds: i64,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub rows: Vec<ReportRow>,
    pub total_seconds: i64,
    pub rounded_total: i64,
}

pub fn build_report(
    entries: &[TimelineEntry],
    source: ReportSource,
    group: GroupBy,
    policy: RoundingPolicy,
    productive_only: bool,
) -> Report {
    let mut rows: Vec<ReportRow> = Vec::new();
    for entry in entries {
        if !matches_source(entry, source) {
            continue;
        }
        if productive_only && (entry.is_afk || entry.productivity_score <= 0) {
            continue;
        }
        let label = group_label(entry, group);
        if let Some(row) = rows.iter_mut().find(|row| row.label == label) {
            row.seconds += entry.duration_secs.max(0);
            row.count += 1;
        } else {
            rows.push(ReportRow {
                label,
                seconds: entry.duration_secs.max(0),
                rounded_seconds: 0,
                count: 1,
            });
        }
    }
    for row in &mut rows {
        row.rounded_seconds = policy.apply(row.seconds);
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.rounded_seconds));
    let total_seconds = rows.iter().map(|row| row.seconds).sum();
    Report {
        rounded_total: policy.apply(total_seconds),
        total_seconds,
        rows,
    }
}

fn matches_source(entry: &TimelineEntry, source: ReportSource) -> bool {
    match source {
        ReportSource::Manual => entry.is_manual,
        ReportSource::Automatic => !entry.is_manual,
        ReportSource::Combined => true,
    }
}

fn group_label(entry: &TimelineEntry, group: GroupBy) -> String {
    match group {
        GroupBy::Category => {
            if entry.category_name.is_empty() {
                "Uncategorized".to_string()
            } else {
                entry.category_name.clone()
            }
        }
        GroupBy::App => entry.app_name.clone(),
        GroupBy::Day => day_label(entry.start_ts),
    }
}

pub fn today_bounds(now: i64, utc_offset_secs: i32) -> (i64, i64) {
    let offset = i64::from(utc_offset_secs);
    let local = now + offset;
    let start = local - local.rem_euclid(86_400) - offset;
    (start, now)
}

pub fn current_today_bounds() -> (i64, i64) {
    let now = Utc::now();
    today_bounds(
        now.timestamp(),
        chrono::Local::now().offset().local_minus_utc(),
    )
}

pub fn day_label(ts: i64) -> String {
    Utc.timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

pub fn invoice_amount(rounded_seconds: i64, hourly_rate: f64) -> f64 {
    (rounded_seconds as f64 / 3600.0) * hourly_rate
}

pub fn format_hours(seconds: i64) -> String {
    let hours = seconds as f64 / 3600.0;
    format!("{hours:.2}")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn invoice_html(title: &str, client: &str, report: &Report, hourly_rate: f64) -> String {
    let amount = invoice_amount(report.rounded_total, hourly_rate);
    let mut rows = String::new();
    for row in &report.rows {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape(&row.label),
            format_hours(row.rounded_seconds),
            row.count
        ));
    }
    format!(
        r#"<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>{title}</title>
<style>
body {{ background:#060709; color:#e8e6e3; font-family:sans-serif; }}
table {{ border-collapse:collapse; width:100%; }}
td,th {{ border-bottom:1px solid #11141B; padding:8px; text-align:left; }}
.gold {{ color:#E8B86D; }}
</style></head>
<body>
<h1 class="gold">{title}</h1>
<p>{client}</p>
<table><thead><tr><th>Item</th><th>Hours</th><th>Count</th></tr></thead>
<tbody>{rows}</tbody></table>
<p>Total {hours} h · {rate:.2}/h · <strong class="gold">{amount:.2}</strong></p>
</body></html>"#,
        title = escape(title),
        client = escape(client),
        rows = rows,
        hours = format_hours(report.rounded_total),
        rate = hourly_rate,
        amount = amount,
    )
}

pub fn invoice_plain(title: &str, client: &str, report: &Report, hourly_rate: f64) -> String {
    let mut lines = vec![title.to_string(), client.to_string(), String::new()];
    for row in &report.rows {
        lines.push(format!(
            "{}  {} h  ({})",
            row.label,
            format_hours(row.rounded_seconds),
            row.count
        ));
    }
    lines.push(String::new());
    lines.push(format!(
        "Total {} h  {:.2}",
        format_hours(report.rounded_total),
        invoice_amount(report.rounded_total, hourly_rate)
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::TimelineEntry;

    fn span(secs: i64, app: &str, category: &str, manual: bool) -> TimelineEntry {
        TimelineEntry {
            id: secs,
            start_ts: 1_700_000_000,
            end_ts: 1_700_000_000 + secs,
            duration_secs: secs,
            app_name: app.into(),
            window_title: None,
            bundle_id: None,
            category_name: category.into(),
            category_color: None,
            productivity_score: 1,
            is_afk: false,
            is_manual: manual,
        }
    }

    #[test]
    fn today_starts_on_a_local_midnight() {
        let (start, now) = today_bounds(1_700_000_123, 0);
        assert_eq!(start, 1_699_920_000);
        assert!(start <= now);
        assert!(now - start < 86_400);
    }

    #[test]
    fn rounding_matches_the_macos_policy() {
        assert_eq!(RoundingPolicy::Up5m.apply(1), 300);
        assert_eq!(RoundingPolicy::Up6m.apply(1), 360);
        assert_eq!(RoundingPolicy::Up15m.apply(1), 900);
        assert_eq!(RoundingPolicy::Nearest15m.apply(400), 0);
        assert_eq!(RoundingPolicy::Nearest15m.apply(500), 900);
        assert_eq!(RoundingPolicy::Exact.apply(0), 0);
    }

    #[test]
    fn grouping_rounds_the_combined_total() {
        let entries = vec![
            span(100, "Code", "Dev", false),
            span(50, "Mail", "Dev", true),
        ];
        let report = build_report(
            &entries,
            ReportSource::Combined,
            GroupBy::Category,
            RoundingPolicy::Up5m,
            false,
        );
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.total_seconds, 150);
        assert_eq!(report.rounded_total, 300);
        assert_eq!(report.rows[0].count, 2);
        assert!((invoice_amount(300, 120.0) - 10.0).abs() < f64::EPSILON);
    }

    #[test]
    fn html_escapes_title_and_client() {
        let report = build_report(
            &[span(60, "A & B", "Dev", false)],
            ReportSource::Automatic,
            GroupBy::App,
            RoundingPolicy::Exact,
            false,
        );
        let html = invoice_html("Hours", "Ada <Studio>", &report, 0.0);
        assert!(html.contains("A &amp; B"));
        assert!(html.contains("Ada &lt;Studio&gt;"));
        assert!(!html.contains("Ada <Studio>"));
    }
}
