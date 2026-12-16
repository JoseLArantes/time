use crate::merge::TimelineEntry;

const MICRO_GLANCE_MAX_SECS: i64 = 60;
const FOCUS_MIN_SECS: i64 = 300;
const ABSORB_NEIGHBOR_MIN_SECS: i64 = 180;
const BREAK_MIN_GAP_SECS: i64 = 300;
const MERGE_MAX_GAP_SECS: i64 = 180;
const RECENT_MOMENTUM_WINDOW_SECS: i64 = 900;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayViewMode {
    SmartChunks,
    Hourly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayBlockKind {
    Focus,
    Fragmented,
    AfkBreak,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayAppSlice {
    pub id: String,
    pub app_name: String,
    pub category_name: String,
    pub productivity_score: i32,
    pub duration_secs: i64,
    pub top_title: Option<String>,
    pub span_count: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DayBlock {
    pub id: String,
    pub kind: DayBlockKind,
    pub start_ts: i64,
    pub end_ts: i64,
    pub duration_secs: i64,
    pub title: String,
    pub subtitle: String,
    pub dominant_category: String,
    pub dominant_app: String,
    pub productivity_score: i32,
    pub weighted_pulse: f64,
    pub switch_count: i32,
    pub absorbed_glances: i32,
    pub apps: Vec<DayAppSlice>,
    pub raw_spans: Vec<TimelineEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DayHourBucket {
    pub hour: i32,
    pub active_secs: i64,
    pub afk_secs: i64,
    pub productive_secs: i64,
    pub neutral_secs: i64,
    pub distracting_secs: i64,
    pub dominant_score: i32,
    pub switch_count: i32,
    pub pulse: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayMomentumKind {
    DeepFocus,
    Steady,
    Fragmented,
    Away,
    NoData,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayMomentum {
    pub kind: DayMomentumKind,
    pub headline: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DaySummaryMetrics {
    pub total_active_secs: i64,
    pub deep_focus_secs: i64,
    pub fragmented_secs: i64,
    pub break_secs: i64,
    pub pulse: f64,
    pub peak_hour: Option<i32>,
    pub momentum: DayMomentum,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DaySnapshot {
    pub day_start_ts: i64,
    pub day_end_ts: i64,
    pub blocks: Vec<DayBlock>,
    pub hourly_buckets: Vec<DayHourBucket>,
    pub metrics: DaySummaryMetrics,
}

#[derive(Clone)]
struct CategoryRun {
    category_name: String,
    spans: Vec<TimelineEntry>,
    absorbed_glances: i32,
}

/// Local midnight for `ts`, using the same offset `report::today_bounds` uses.
pub fn start_of_day(ts: i64, utc_offset_secs: i32) -> i64 {
    let offset = i64::from(utc_offset_secs);
    let local = ts.saturating_add(offset);
    local - local.rem_euclid(86_400) - offset
}

/// Hours, minutes, and seconds in the same shape as the macOS day view.
pub fn format_duration(total_secs: i64) -> String {
    let secs = total_secs.max(0);
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;
    if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}

pub fn build(
    entries: &[TimelineEntry],
    day_start: i64,
    now: i64,
    mode: DayViewMode,
    utc_offset_secs: i32,
) -> DaySnapshot {
    let day_start_ts = start_of_day(day_start, utc_offset_secs);
    let day_end_ts = day_start_ts + 86_400;
    let clipped = clip_and_sort(entries, day_start_ts, day_end_ts);
    let hourly_buckets = build_hourly_buckets(&clipped, day_start_ts);
    let smart_blocks = build_smart_blocks(&clipped);
    let blocks = match mode {
        DayViewMode::SmartChunks => smart_blocks.clone(),
        DayViewMode::Hourly => build_hourly_blocks(&clipped, day_start_ts),
    };
    let metrics = compute_metrics(
        &clipped,
        &smart_blocks,
        &hourly_buckets,
        day_start_ts,
        day_end_ts,
        now,
    );
    DaySnapshot {
        day_start_ts,
        day_end_ts,
        blocks,
        hourly_buckets,
        metrics,
    }
}

fn clip_and_sort(
    entries: &[TimelineEntry],
    day_start_ts: i64,
    day_end_ts: i64,
) -> Vec<TimelineEntry> {
    let mut clipped = Vec::new();
    for entry in entries {
        let start = entry.start_ts.max(day_start_ts);
        let end = entry.end_ts.min(day_end_ts);
        let duration = end - start;
        if duration <= 0 {
            continue;
        }
        if start == entry.start_ts && end == entry.end_ts && duration == entry.duration_secs {
            clipped.push(entry.clone());
        } else {
            let mut copy = entry.clone();
            copy.start_ts = start;
            copy.end_ts = end;
            copy.duration_secs = duration;
            clipped.push(copy);
        }
    }
    clipped.sort_by(|left, right| {
        left.start_ts
            .cmp(&right.start_ts)
            .then_with(|| left.id.cmp(&right.id))
    });
    clipped
}

fn build_hourly_buckets(clipped: &[TimelineEntry], day_start_ts: i64) -> Vec<DayHourBucket> {
    let mut active = [0_i64; 24];
    let mut afk = [0_i64; 24];
    let mut productive = [0_i64; 24];
    let mut neutral = [0_i64; 24];
    let mut distracting = [0_i64; 24];
    let mut weighted_score_sum = [0_f64; 24];
    let mut switches = [0_i32; 24];
    let mut last_app: [Option<String>; 24] = Default::default();

    for entry in clipped {
        let mut cursor = entry.start_ts;
        while cursor < entry.end_ts {
            let hour_index = (((cursor - day_start_ts) / 3600).clamp(0, 23)) as usize;
            let hour_end = (day_start_ts + (hour_index as i64 + 1) * 3600).min(entry.end_ts);
            let slice = (hour_end - cursor).max(0);
            if slice > 0 {
                if entry.is_afk {
                    afk[hour_index] += slice;
                } else {
                    active[hour_index] += slice;
                    if entry.productivity_score > 0 {
                        productive[hour_index] += slice;
                    } else if entry.productivity_score < 0 {
                        distracting[hour_index] += slice;
                    } else {
                        neutral[hour_index] += slice;
                    }
                    weighted_score_sum[hour_index] +=
                        f64::from(entry.productivity_score) * slice as f64;
                    if let Some(previous) = &last_app[hour_index] {
                        if previous != &entry.app_name {
                            switches[hour_index] += 1;
                        }
                    }
                    last_app[hour_index] = Some(entry.app_name.clone());
                }
            }
            cursor = hour_end;
        }
    }

    (0..24)
        .map(|hour| {
            let active_secs = active[hour];
            let (pulse, dominant_score) = if active_secs > 0 {
                let average = weighted_score_sum[hour] / active_secs as f64;
                let pulse = ((average + 2.0) / 4.0) * 100.0;
                let dominant = if productive[hour] >= neutral[hour]
                    && productive[hour] >= distracting[hour]
                    && productive[hour] > 0
                {
                    1
                } else if distracting[hour] > productive[hour] && distracting[hour] >= neutral[hour]
                {
                    -1
                } else {
                    0
                };
                (pulse, dominant)
            } else {
                (0.0, 0)
            };
            DayHourBucket {
                hour: hour as i32,
                active_secs,
                afk_secs: afk[hour],
                productive_secs: productive[hour],
                neutral_secs: neutral[hour],
                distracting_secs: distracting[hour],
                dominant_score,
                switch_count: switches[hour],
                pulse,
            }
        })
        .collect()
}

fn build_smart_blocks(clipped: &[TimelineEntry]) -> Vec<DayBlock> {
    let active: Vec<&TimelineEntry> = clipped.iter().filter(|entry| !entry.is_afk).collect();
    if active.is_empty() {
        return Vec::new();
    }
    let mut islands: Vec<Vec<TimelineEntry>> = Vec::new();
    let mut current: Vec<TimelineEntry> = Vec::new();
    for entry in &active {
        let split = if let Some(previous) = current.last() {
            entry.start_ts - previous.end_ts >= BREAK_MIN_GAP_SECS
        } else {
            false
        };
        if split {
            islands.push(std::mem::take(&mut current));
        }
        current.push((*entry).clone());
    }
    if !current.is_empty() {
        islands.push(current);
    }

    let total_active_count = active.len();
    let mut blocks = Vec::new();
    for (index, island) in islands.iter().enumerate() {
        if index > 0 {
            let previous_end = islands[index - 1].last().map(|entry| entry.end_ts);
            let next_start = island.first().map(|entry| entry.start_ts);
            if let Some(previous_end) = previous_end {
                if let Some(next_start) = next_start {
                    let gap = next_start - previous_end;
                    if gap >= BREAK_MIN_GAP_SECS {
                        blocks.push(make_break_block(previous_end, next_start, index));
                    }
                }
            }
        }
        blocks.extend(process_island(island, total_active_count));
    }

    let has_substantial = blocks
        .iter()
        .any(|block| block.kind != DayBlockKind::AfkBreak && block.duration_secs >= 60);
    if has_substantial {
        blocks.retain(|block| block.kind == DayBlockKind::AfkBreak || block.duration_secs >= 60);
    }
    blocks
}

fn process_island(island: &[TimelineEntry], total_active_count: usize) -> Vec<DayBlock> {
    let mut runs: Vec<CategoryRun> = Vec::new();
    for entry in island {
        let extend = if let Some(last) = runs.last() {
            last.category_name == entry.category_name
        } else {
            false
        };
        if extend {
            if let Some(last) = runs.last_mut() {
                last.spans.push(entry.clone());
            }
        } else {
            runs.push(CategoryRun {
                category_name: entry.category_name.clone(),
                spans: vec![entry.clone()],
                absorbed_glances: 0,
            });
        }
    }

    let absorbed = absorb_glances(runs);
    let merged = merge_runs(absorbed);
    let merged_count = merged.len();
    let mut result = Vec::new();
    let mut pending: Vec<CategoryRun> = Vec::new();
    for run in merged {
        let switches = count_app_switches(&run.spans);
        let is_focus = run_duration(&run) >= FOCUS_MIN_SECS
            || (merged_count == 1 && run_duration(&run) >= 60 && switches <= 2);
        if is_focus {
            flush_fragmented(&mut pending, &mut result, total_active_count);
            result.push(make_focus_block(&run));
        } else {
            pending.push(run);
        }
    }
    flush_fragmented(&mut pending, &mut result, total_active_count);
    result
}

fn absorb_glances(mut runs: Vec<CategoryRun>) -> Vec<CategoryRun> {
    let mut absorbed: Vec<CategoryRun> = Vec::new();
    let mut index = 0;
    while index < runs.len() {
        if run_duration(&runs[index]) < MICRO_GLANCE_MAX_SECS {
            let sandwiched = if index + 1 < runs.len() {
                absorbed
                    .last()
                    .map(|previous| previous.category_name == runs[index + 1].category_name)
                    .unwrap_or(false)
            } else {
                false
            };
            if sandwiched {
                let glance = runs[index].clone();
                if let Some(previous) = absorbed.last_mut() {
                    let extra = 1 + glance.absorbed_glances;
                    previous.spans.extend(glance.spans);
                    previous.absorbed_glances += extra;
                }
                index += 1;
                continue;
            }
            let absorb_previous = if let Some(previous) = absorbed.last() {
                run_duration(previous) >= ABSORB_NEIGHBOR_MIN_SECS
                    && run_start(&runs[index]) - run_end(previous) < 120
            } else {
                false
            };
            if absorb_previous {
                let glance = runs[index].clone();
                if let Some(previous) = absorbed.last_mut() {
                    let extra = 1 + glance.absorbed_glances;
                    previous.spans.extend(glance.spans);
                    previous.absorbed_glances += extra;
                }
                index += 1;
                continue;
            }
            if index + 1 < runs.len()
                && run_duration(&runs[index + 1]) >= ABSORB_NEIGHBOR_MIN_SECS
                && run_start(&runs[index + 1]) - run_end(&runs[index]) < 120
            {
                let glance = runs[index].clone();
                let extra = 1 + glance.absorbed_glances;
                let mut spans = glance.spans;
                spans.append(&mut runs[index + 1].spans);
                runs[index + 1].spans = spans;
                runs[index + 1].absorbed_glances += extra;
                index += 1;
                continue;
            }
        }
        absorbed.push(runs[index].clone());
        index += 1;
    }
    absorbed
}

fn merge_runs(absorbed: Vec<CategoryRun>) -> Vec<CategoryRun> {
    let mut merged: Vec<CategoryRun> = Vec::new();
    for run in absorbed {
        let can_merge = if let Some(last) = merged.last() {
            last.category_name == run.category_name
                && run_start(&run) - run_end(last) < MERGE_MAX_GAP_SECS
        } else {
            false
        };
        if can_merge {
            if let Some(last) = merged.last_mut() {
                last.absorbed_glances += run.absorbed_glances;
                last.spans.extend(run.spans);
            }
        } else {
            merged.push(run);
        }
    }
    merged
}

fn flush_fragmented(
    pending: &mut Vec<CategoryRun>,
    result: &mut Vec<DayBlock>,
    total_active_count: usize,
) {
    if pending.is_empty() {
        return;
    }
    let mut all_spans = Vec::new();
    let mut absorbed = 0;
    for run in pending.drain(..) {
        absorbed += run.absorbed_glances;
        all_spans.extend(run.spans);
    }
    let total = sum_duration(&all_spans);
    if total >= 60 || total_active_count == all_spans.len() {
        result.push(make_fragmented_block(&all_spans, absorbed));
    }
}

fn build_hourly_blocks(clipped: &[TimelineEntry], day_start_ts: i64) -> Vec<DayBlock> {
    let active: Vec<&TimelineEntry> = clipped.iter().filter(|entry| !entry.is_afk).collect();
    if active.is_empty() {
        return Vec::new();
    }
    let mut by_hour: Vec<Vec<TimelineEntry>> = (0..24).map(|_| Vec::new()).collect();
    for entry in &active {
        let hour = (((entry.start_ts - day_start_ts) / 3600).clamp(0, 23)) as usize;
        by_hour[hour].push((*entry).clone());
    }
    let total_active = active
        .iter()
        .fold(0, |sum, entry| sum + entry.duration_secs);
    let hours: Vec<usize> = by_hour
        .iter()
        .enumerate()
        .filter(|(_, spans)| {
            let duration = sum_duration(spans);
            duration >= 60 || total_active < 60
        })
        .map(|(hour, _)| hour)
        .collect();

    let mut blocks = Vec::new();
    for (index, hour) in hours.iter().copied().enumerate() {
        if index > 0 {
            let previous_hour = hours[index - 1];
            if hour - previous_hour > 1 {
                let previous_end = by_hour[previous_hour].last().map(|entry| entry.end_ts);
                let next_start = by_hour[hour].first().map(|entry| entry.start_ts);
                if let Some(previous_end) = previous_end {
                    if let Some(next_start) = next_start {
                        if next_start - previous_end >= BREAK_MIN_GAP_SECS {
                            blocks.push(make_break_block(previous_end, next_start, index));
                        }
                    }
                }
            }
        }
        let spans = &by_hour[hour];
        let Some(first) = spans.first() else {
            continue;
        };
        let Some(last) = spans.last() else {
            continue;
        };
        let apps = aggregate_apps(spans);
        let total = sum_duration(spans);
        let (category_name, category_score) = dominant_category(spans);
        let category_secs = spans
            .iter()
            .filter(|span| span.category_name == category_name)
            .fold(0, |sum, span| sum + span.duration_secs);
        let focused = total > 0 && (category_secs as f64) / (total as f64) >= 0.55;
        let hour_label = format!("{hour:02}:00");
        let switches = count_app_switches(spans);
        let top_apps = apps
            .iter()
            .take(3)
            .map(|app| app.app_name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if focused {
            blocks.push(DayBlock {
                id: format!("hour-{hour}"),
                kind: DayBlockKind::Focus,
                start_ts: first.start_ts,
                end_ts: last.end_ts,
                duration_secs: total,
                title: format!("{hour_label} · {category_name}"),
                subtitle: top_apps,
                dominant_category: category_name,
                dominant_app: apps
                    .first()
                    .map(|app| app.app_name.clone())
                    .unwrap_or_else(|| "Unknown".to_string()),
                productivity_score: category_score,
                weighted_pulse: compute_pulse(spans),
                switch_count: switches,
                absorbed_glances: 0,
                apps,
                raw_spans: spans.clone(),
            });
        } else {
            blocks.push(DayBlock {
                id: format!("hour-{hour}"),
                kind: DayBlockKind::Fragmented,
                start_ts: first.start_ts,
                end_ts: last.end_ts,
                duration_secs: total,
                title: format!("{hour_label} · Mixed Hour"),
                subtitle: format!("{switches} switches · {top_apps}"),
                dominant_category: category_name,
                dominant_app: apps
                    .first()
                    .map(|app| app.app_name.clone())
                    .unwrap_or_else(|| "Mixed".to_string()),
                productivity_score: category_score,
                weighted_pulse: compute_pulse(spans),
                switch_count: switches,
                absorbed_glances: 0,
                apps,
                raw_spans: spans.clone(),
            });
        }
    }
    blocks
}

fn make_focus_block(run: &CategoryRun) -> DayBlock {
    let spans = &run.spans;
    let start_ts = spans.first().map(|span| span.start_ts).unwrap_or(0);
    let end_ts = spans.last().map(|span| span.end_ts).unwrap_or(start_ts);
    let apps = aggregate_apps(spans);
    let (_, category_score) = dominant_category(spans);
    let switches = count_app_switches(spans);
    let top_apps = apps
        .iter()
        .take(2)
        .map(|app| app.app_name.as_str())
        .collect::<Vec<_>>()
        .join(" · ");
    let subtitle = if run.absorbed_glances > 0 {
        let word = if run.absorbed_glances == 1 {
            "glance"
        } else {
            "glances"
        };
        format!(
            "{top_apps} · {} brief {word} absorbed",
            run.absorbed_glances
        )
    } else {
        top_apps
    };
    DayBlock {
        id: format!("focus-{start_ts}-{end_ts}"),
        kind: DayBlockKind::Focus,
        start_ts,
        end_ts,
        duration_secs: sum_duration(spans),
        title: run.category_name.clone(),
        subtitle,
        dominant_category: run.category_name.clone(),
        dominant_app: apps
            .first()
            .map(|app| app.app_name.clone())
            .unwrap_or_else(|| "Unknown".to_string()),
        productivity_score: category_score,
        weighted_pulse: compute_pulse(spans),
        switch_count: switches,
        absorbed_glances: run.absorbed_glances,
        apps,
        raw_spans: spans.clone(),
    }
}

fn make_fragmented_block(spans: &[TimelineEntry], absorbed_glances: i32) -> DayBlock {
    let start_ts = spans.first().map(|span| span.start_ts).unwrap_or(0);
    let end_ts = spans.last().map(|span| span.end_ts).unwrap_or(start_ts);
    let apps = aggregate_apps(spans);
    let switches = count_app_switches(spans).max(1);
    let (category_name, category_score) = dominant_category(spans);
    let top_apps = apps
        .iter()
        .take(3)
        .map(|app| app.app_name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let word = if switches == 1 { "switch" } else { "switches" };
    DayBlock {
        id: format!("cluster-{start_ts}-{end_ts}"),
        kind: DayBlockKind::Fragmented,
        start_ts,
        end_ts,
        duration_secs: sum_duration(spans),
        title: "Fragmented · Context Switching".to_string(),
        subtitle: format!("{switches} {word} · {top_apps}"),
        dominant_category: category_name,
        dominant_app: apps
            .first()
            .map(|app| app.app_name.clone())
            .unwrap_or_else(|| "Mixed".to_string()),
        productivity_score: category_score,
        weighted_pulse: compute_pulse(spans),
        switch_count: switches,
        absorbed_glances,
        apps,
        raw_spans: spans.to_vec(),
    }
}

fn make_break_block(start_ts: i64, end_ts: i64, index: usize) -> DayBlock {
    DayBlock {
        id: format!("break-{index}-{start_ts}"),
        kind: DayBlockKind::AfkBreak,
        start_ts,
        end_ts,
        duration_secs: (end_ts - start_ts).max(0),
        title: "Break / Away".to_string(),
        subtitle: "Idle or away from computer".to_string(),
        dominant_category: "Break".to_string(),
        dominant_app: "Away".to_string(),
        productivity_score: 0,
        weighted_pulse: 50.0,
        switch_count: 0,
        absorbed_glances: 0,
        apps: Vec::new(),
        raw_spans: Vec::new(),
    }
}

fn aggregate_apps(spans: &[TimelineEntry]) -> Vec<DayAppSlice> {
    struct Acc {
        category_name: String,
        score: i32,
        duration_secs: i64,
        span_count: i32,
        title_durations: Vec<(String, i64)>,
    }
    let mut by_app: Vec<(String, Acc)> = Vec::new();
    for span in spans {
        let existing = by_app.iter_mut().find(|(name, _)| name == &span.app_name);
        if let Some((_, acc)) = existing {
            acc.duration_secs += span.duration_secs;
            acc.span_count += 1;
            push_title(&mut acc.title_durations, span);
        } else {
            let mut acc = Acc {
                category_name: span.category_name.clone(),
                score: span.productivity_score,
                duration_secs: span.duration_secs,
                span_count: 1,
                title_durations: Vec::new(),
            };
            push_title(&mut acc.title_durations, span);
            by_app.push((span.app_name.clone(), acc));
        }
    }
    let mut slices: Vec<DayAppSlice> = by_app
        .into_iter()
        .map(|(app_name, acc)| DayAppSlice {
            id: app_name.clone(),
            app_name,
            category_name: acc.category_name,
            productivity_score: acc.score,
            duration_secs: acc.duration_secs,
            top_title: top_title(&acc.title_durations),
            span_count: acc.span_count,
        })
        .collect();
    slices.sort_by(|left, right| right.duration_secs.cmp(&left.duration_secs));
    slices
}

fn push_title(titles: &mut Vec<(String, i64)>, span: &TimelineEntry) {
    let Some(raw) = span.window_title.as_deref() else {
        return;
    };
    let title = raw.trim();
    if title.is_empty() {
        return;
    }
    if let Some((_, duration)) = titles.iter_mut().find(|(name, _)| name == title) {
        *duration += span.duration_secs;
    } else {
        titles.push((title.to_string(), span.duration_secs));
    }
}

fn top_title(titles: &[(String, i64)]) -> Option<String> {
    let mut best: Option<(i64, &str)> = None;
    for (title, duration) in titles {
        let replace = match best {
            None => true,
            Some((best_duration, _)) => *duration > best_duration,
        };
        if replace {
            best = Some((*duration, title));
        }
    }
    best.map(|(_, title)| title.to_string())
}

fn dominant_category(spans: &[TimelineEntry]) -> (String, i32) {
    let mut totals: Vec<(String, i64, i32)> = Vec::new();
    for span in spans {
        if let Some(slot) = totals
            .iter_mut()
            .find(|(name, _, _)| name == &span.category_name)
        {
            slot.1 += span.duration_secs;
            slot.2 = span.productivity_score;
        } else {
            totals.push((
                span.category_name.clone(),
                span.duration_secs,
                span.productivity_score,
            ));
        }
    }
    let mut best_name = "Uncategorized".to_string();
    let mut best_score = 0;
    let mut best_secs = -1_i64;
    for (name, secs, score) in totals {
        if secs > best_secs {
            best_secs = secs;
            best_score = score;
            best_name = name;
        }
    }
    (best_name, best_score)
}

fn count_app_switches(spans: &[TimelineEntry]) -> i32 {
    let mut count = 0;
    let mut last_app: Option<&str> = None;
    for span in spans {
        if let Some(previous) = last_app {
            if previous != span.app_name {
                count += 1;
            }
        }
        last_app = Some(span.app_name.as_str());
    }
    count
}

fn compute_pulse(spans: &[TimelineEntry]) -> f64 {
    let total = sum_duration(spans);
    if total <= 0 {
        return 50.0;
    }
    let weighted = spans.iter().fold(0.0, |sum, span| {
        sum + f64::from(span.productivity_score) * span.duration_secs as f64
    });
    let average = weighted / total as f64;
    ((average + 2.0) / 4.0) * 100.0
}

fn compute_metrics(
    clipped: &[TimelineEntry],
    smart_blocks: &[DayBlock],
    hourly_buckets: &[DayHourBucket],
    day_start_ts: i64,
    day_end_ts: i64,
    now_ts: i64,
) -> DaySummaryMetrics {
    let active: Vec<&TimelineEntry> = clipped.iter().filter(|entry| !entry.is_afk).collect();
    let total_active_secs = active
        .iter()
        .fold(0, |sum, entry| sum + entry.duration_secs);
    let deep_focus_secs = smart_blocks
        .iter()
        .filter(|block| {
            block.kind == DayBlockKind::Focus
                && block.productivity_score > 0
                && block.duration_secs >= FOCUS_MIN_SECS
        })
        .fold(0, |sum, block| sum + block.duration_secs);
    let fragmented_secs = smart_blocks
        .iter()
        .filter(|block| block.kind == DayBlockKind::Fragmented)
        .fold(0, |sum, block| sum + block.duration_secs);
    let break_secs = smart_blocks
        .iter()
        .filter(|block| block.kind == DayBlockKind::AfkBreak)
        .fold(0, |sum, block| sum + block.duration_secs);
    let pulse = if active.is_empty() {
        0.0
    } else {
        compute_pulse_refs(&active)
    };
    let mut peak_hour = None;
    let mut peak_secs = 0;
    for bucket in hourly_buckets {
        if bucket.active_secs > peak_secs {
            peak_secs = bucket.active_secs;
            peak_hour = Some(bucket.hour);
        }
    }
    let is_today = now_ts >= day_start_ts && now_ts < day_end_ts;
    let momentum = compute_momentum(
        smart_blocks,
        deep_focus_secs,
        fragmented_secs,
        total_active_secs,
        is_today,
        now_ts,
    );
    DaySummaryMetrics {
        total_active_secs,
        deep_focus_secs,
        fragmented_secs,
        break_secs,
        pulse,
        peak_hour,
        momentum,
    }
}

fn compute_pulse_refs(spans: &[&TimelineEntry]) -> f64 {
    let total = spans.iter().fold(0, |sum, span| sum + span.duration_secs);
    if total <= 0 {
        return 50.0;
    }
    let weighted = spans.iter().fold(0.0, |sum, span| {
        sum + f64::from(span.productivity_score) * span.duration_secs as f64
    });
    let average = weighted / total as f64;
    ((average + 2.0) / 4.0) * 100.0
}

fn compute_momentum(
    smart_blocks: &[DayBlock],
    deep_focus_secs: i64,
    fragmented_secs: i64,
    total_active_secs: i64,
    is_today: bool,
    now_ts: i64,
) -> DayMomentum {
    let latest = smart_blocks
        .iter()
        .rev()
        .find(|block| block.kind != DayBlockKind::AfkBreak);
    let Some(latest) = latest else {
        return DayMomentum {
            kind: DayMomentumKind::NoData,
            headline: "No activity yet".to_string(),
            detail: "Waiting for tracked activity on this day".to_string(),
        };
    };
    if total_active_secs <= 0 {
        return DayMomentum {
            kind: DayMomentumKind::NoData,
            headline: "No activity yet".to_string(),
            detail: "Waiting for tracked activity on this day".to_string(),
        };
    }
    if is_today {
        let idle_age = (now_ts - latest.end_ts).max(0);
        if idle_age > RECENT_MOMENTUM_WINDOW_SECS {
            return DayMomentum {
                kind: DayMomentumKind::Away,
                headline: "Away / Break".to_string(),
                detail: format!("Last active {} ago", format_duration(idle_age)),
            };
        }
        return match latest.kind {
            DayBlockKind::Focus if latest.productivity_score > 0 => DayMomentum {
                kind: DayMomentumKind::DeepFocus,
                headline: "In Deep Focus".to_string(),
                detail: format!(
                    "{} · {}",
                    latest.dominant_category,
                    format_duration(latest.duration_secs)
                ),
            },
            DayBlockKind::Focus => DayMomentum {
                kind: DayMomentumKind::Steady,
                headline: "Steady Block".to_string(),
                detail: format!(
                    "{} · {}",
                    latest.dominant_category,
                    format_duration(latest.duration_secs)
                ),
            },
            DayBlockKind::Fragmented => DayMomentum {
                kind: DayMomentumKind::Fragmented,
                headline: "Fragmented".to_string(),
                detail: format!(
                    "{} switches in {} — good time to reset",
                    latest.switch_count,
                    format_duration(latest.duration_secs)
                ),
            },
            DayBlockKind::AfkBreak => DayMomentum {
                kind: DayMomentumKind::Away,
                headline: "Away / Break".to_string(),
                detail: format_duration(latest.duration_secs),
            },
        };
    }
    if deep_focus_secs >= fragmented_secs && deep_focus_secs > 0 {
        let share =
            ((deep_focus_secs as f64 / (total_active_secs.max(1) as f64)) * 100.0).round() as i64;
        return DayMomentum {
            kind: DayMomentumKind::DeepFocus,
            headline: "Focused Day".to_string(),
            detail: format!("{share}% deep focus across the day"),
        };
    }
    if fragmented_secs > deep_focus_secs {
        return DayMomentum {
            kind: DayMomentumKind::Fragmented,
            headline: "Context-Heavy Day".to_string(),
            detail: format!(
                "{} spent context-switching",
                format_duration(fragmented_secs)
            ),
        };
    }
    DayMomentum {
        kind: DayMomentumKind::Steady,
        headline: "Balanced Day".to_string(),
        detail: format!("{} active", format_duration(total_active_secs)),
    }
}

fn sum_duration(spans: &[TimelineEntry]) -> i64 {
    spans.iter().fold(0, |sum, span| sum + span.duration_secs)
}

fn run_start(run: &CategoryRun) -> i64 {
    run.spans.first().map(|span| span.start_ts).unwrap_or(0)
}

fn run_end(run: &CategoryRun) -> i64 {
    run.spans.last().map(|span| span.end_ts).unwrap_or(0)
}

fn run_duration(run: &CategoryRun) -> i64 {
    sum_duration(&run.spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aligned_day_start() -> i64 {
        start_of_day(1_700_000_000, 0)
    }

    fn span(
        id: i64,
        start_offset: i64,
        duration: i64,
        app: &str,
        category: &str,
        score: i32,
    ) -> TimelineEntry {
        let base = aligned_day_start();
        TimelineEntry {
            id,
            start_ts: base + start_offset,
            end_ts: base + start_offset + duration,
            duration_secs: duration,
            app_name: app.to_string(),
            window_title: None,
            bundle_id: Some(format!("com.example.{}", app.to_ascii_lowercase())),
            category_name: category.to_string(),
            category_color: None,
            productivity_score: score,
            is_afk: false,
            is_manual: false,
        }
    }

    #[test]
    fn micro_glance_is_absorbed_into_surrounding_focus_block() {
        let base = aligned_day_start();
        let entries = vec![
            span(1, 9 * 3600, 1200, "Xcode", "Software Development", 2),
            span(2, 9 * 3600 + 1200, 25, "Slack", "Communication", 0),
            span(3, 9 * 3600 + 1225, 900, "Xcode", "Software Development", 2),
        ];
        let snapshot = build(
            &entries,
            base,
            base + 9 * 3600 + 2200,
            DayViewMode::SmartChunks,
            0,
        );
        assert_eq!(snapshot.blocks.len(), 1);
        let block = &snapshot.blocks[0];
        assert_eq!(block.kind, DayBlockKind::Focus);
        assert_eq!(block.dominant_category, "Software Development");
        assert_eq!(block.absorbed_glances, 1);
        assert_eq!(block.duration_secs, 2125);
        assert_eq!(block.raw_spans.len(), 3);
        assert_eq!(snapshot.metrics.momentum.kind, DayMomentumKind::DeepFocus);
    }

    #[test]
    fn rapid_short_switches_collapse_into_fragmented_cluster() {
        let base = aligned_day_start();
        let entries = vec![
            span(1, 10 * 3600, 90, "Slack", "Communication", 0),
            span(2, 10 * 3600 + 90, 110, "Chrome", "Browsers", -1),
            span(3, 10 * 3600 + 200, 80, "Mail", "Communication", 0),
            span(4, 10 * 3600 + 280, 100, "Finder", "System", 0),
        ];
        let snapshot = build(
            &entries,
            base,
            base + 10 * 3600 + 400,
            DayViewMode::SmartChunks,
            0,
        );
        assert_eq!(snapshot.blocks.len(), 1);
        let block = &snapshot.blocks[0];
        assert_eq!(block.kind, DayBlockKind::Fragmented);
        assert_eq!(block.switch_count, 3);
        assert_eq!(block.duration_secs, 380);
        assert_eq!(snapshot.metrics.fragmented_secs, 380);
        assert_eq!(snapshot.metrics.momentum.kind, DayMomentumKind::Fragmented);
    }

    #[test]
    fn gap_of_five_minutes_or_more_produces_break_block() {
        let base = aligned_day_start();
        let entries = vec![
            span(1, 9 * 3600, 600, "Xcode", "Software Development", 2),
            span(2, 9 * 3600 + 1500, 600, "Xcode", "Software Development", 2),
        ];
        let snapshot = build(
            &entries,
            base,
            base + 9 * 3600 + 2200,
            DayViewMode::SmartChunks,
            0,
        );
        assert_eq!(snapshot.blocks.len(), 3);
        assert_eq!(snapshot.blocks[0].kind, DayBlockKind::Focus);
        assert_eq!(snapshot.blocks[1].kind, DayBlockKind::AfkBreak);
        assert_eq!(snapshot.blocks[1].duration_secs, 900);
        assert_eq!(snapshot.blocks[2].kind, DayBlockKind::Focus);
    }

    #[test]
    fn hourly_mode_and_cross_hour_bucket_splitting() {
        let base = aligned_day_start();
        let entries = vec![span(
            1,
            9 * 3600 + 1800,
            3600,
            "Xcode",
            "Software Development",
            2,
        )];
        let snapshot = build(&entries, base, base + 11 * 3600, DayViewMode::Hourly, 0);
        assert_eq!(snapshot.hourly_buckets[9].active_secs, 1800);
        assert_eq!(snapshot.hourly_buckets[10].active_secs, 1800);
        assert_eq!(snapshot.blocks.len(), 1);
        assert_eq!(snapshot.blocks[0].title, "09:00 · Software Development");
        assert_eq!(snapshot.metrics.momentum.kind, DayMomentumKind::Away);
    }

    #[test]
    fn empty_day_produces_no_data_momentum() {
        let base = aligned_day_start();
        let snapshot = build(&[], base, base, DayViewMode::SmartChunks, 0);
        assert!(snapshot.blocks.is_empty());
        assert_eq!(snapshot.metrics.momentum.kind, DayMomentumKind::NoData);
    }
}
