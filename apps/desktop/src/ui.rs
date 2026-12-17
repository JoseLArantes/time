use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::TimeZone;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::api::{self, Category, ManualEntry};
use crate::day::{self, DayBlock, DayBlockKind, DayViewMode};
use crate::merge::{self, TimelineEntry};
use crate::paths;
use crate::report::{self, GroupBy, ReportSource, RoundingPolicy};

slint::include_modules!();

const BASE: &str = "http://127.0.0.1:5600";

const RULE_FIELDS: [&str; 4] = ["app_name", "bundle_id", "window_title", "domain"];
const RULE_MATCHES: [&str; 3] = ["contains", "exact", "regex"];
const RULE_ACTIONS: [&str; 2] = ["ignore", "redact_title"];

enum UiEvent {
    #[cfg(target_os = "linux")]
    Show,
    #[cfg(target_os = "linux")]
    StartDaemon,
    #[cfg(target_os = "linux")]
    Quit,
    Data(Box<Snapshot>),
}

struct Snapshot {
    online: bool,
    current_app: String,
    capability: String,
    active_secs: i64,
    afk_secs: i64,
    pulse: f64,
    bars: Vec<(String, i64)>,
    timeline: Vec<TimelineEntry>,
    categories: Vec<Category>,
    rules: Vec<api::CategorizationRule>,
    privacy: Vec<api::PrivacyRule>,
    manuals: Vec<ManualEntry>,
    active_timer: Option<ManualEntry>,
    day_entries: Vec<TimelineEntry>,
    day_start: i64,
    now: i64,
    error: Option<String>,
}

struct Supervisor {
    child: Mutex<Option<std::process::Child>>,
    busy: AtomicBool,
}

struct App {
    ui: slint::Weak<MainWindow>,
    tx: std::sync::mpsc::Sender<UiEvent>,
    supervisor: Arc<Supervisor>,
    spans: RefCell<Vec<TimelineEntry>>,
    manuals: RefCell<Vec<ManualEntry>>,
    categories: RefCell<Vec<Category>>,
    rules: RefCell<Vec<api::CategorizationRule>>,
    privacy: RefCell<Vec<api::PrivacyRule>>,
    category_ids: RefCell<Vec<Option<i64>>>,
    editing_entry: RefCell<Option<ManualEntry>>,
    editing_category: Cell<i64>,
    editing_rule: Cell<i64>,
    invoice_plain: RefCell<String>,
    invoice_html: RefCell<String>,
    day_entries: RefCell<Vec<TimelineEntry>>,
    day_start: Cell<i64>,
    now: Cell<i64>,
    day_offset: Cell<i64>,
    selected_block: RefCell<Option<String>>,
    suppress: Cell<bool>,
}

pub fn run() {
    let ui = match MainWindow::new() {
        Ok(ui) => ui,
        Err(err) => {
            eprintln!("time-desktop: {err}");
            std::process::exit(1);
        }
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let supervisor = Arc::new(Supervisor {
        child: Mutex::new(None),
        busy: AtomicBool::new(false),
    });
    let app = Rc::new(App {
        ui: ui.as_weak(),
        tx,
        supervisor: Arc::clone(&supervisor),
        spans: RefCell::new(Vec::new()),
        manuals: RefCell::new(Vec::new()),
        categories: RefCell::new(Vec::new()),
        rules: RefCell::new(Vec::new()),
        privacy: RefCell::new(Vec::new()),
        category_ids: RefCell::new(Vec::new()),
        editing_entry: RefCell::new(None),
        editing_category: Cell::new(-1),
        editing_rule: Cell::new(-1),
        invoice_plain: RefCell::new(String::new()),
        invoice_html: RefCell::new(String::new()),
        day_entries: RefCell::new(Vec::new()),
        day_start: Cell::new(0),
        now: Cell::new(0),
        day_offset: Cell::new(0),
        selected_block: RefCell::new(None),
        suppress: Cell::new(false),
    });

    ui.set_data_dir_label(format!("Data directory  {}", paths::data_dir().display()).into());
    ui.set_token_label(format!("Token  {}", paths::token_path().display()).into());
    ui.set_settings_hint(settings_hint().into());
    ui.set_app_autostart(paths::app_autostart_enabled());
    ui.set_daemon_autostart(paths::daemon_autostart_enabled());
    wire(&ui, &app);

    let shutdown = Arc::clone(&supervisor);
    ui.window().on_close_requested(move || {
        stop_spawned(&shutdown);
        slint::CloseRequestResponse::HideWindow
    });

    #[cfg(target_os = "linux")]
    spawn_tray(app.tx.clone());

    #[cfg(target_os = "linux")]
    let events = ui.as_weak();
    let event_app = Rc::clone(&app);
    let event_timer = slint::Timer::default();
    event_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(200),
        move || {
            while let Ok(event) = rx.try_recv() {
                match event {
                    #[cfg(target_os = "linux")]
                    UiEvent::Show => {
                        if let Some(window) = events.upgrade() {
                            let _ = window.window().show();
                        }
                    }
                    #[cfg(target_os = "linux")]
                    UiEvent::StartDaemon => ensure_daemon(&event_app.supervisor),
                    #[cfg(target_os = "linux")]
                    UiEvent::Quit => quit_app(&event_app),
                    UiEvent::Data(snapshot) => apply(&event_app, *snapshot),
                }
            }
        },
    );

    let refresh_app = Rc::clone(&app);
    let refresh_timer = slint::Timer::default();
    refresh_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(5),
        move || {
            request_refresh(&refresh_app);
        },
    );

    let kick_app = Rc::clone(&app);
    let kick = slint::Timer::default();
    kick.start(
        slint::TimerMode::SingleShot,
        Duration::from_millis(40),
        move || {
            request_refresh(&kick_app);
        },
    );

    if let Err(err) = ui.run() {
        eprintln!("time-desktop: {err}");
        std::process::exit(1);
    }
    stop_spawned(&supervisor);
}

fn wire(ui: &MainWindow, app: &Rc<App>) {
    ui.on_range_changed({
        let app = Rc::clone(app);
        move || request_refresh(&app)
    });
    ui.on_shift_day({
        let app = Rc::clone(app);
        move |delta| {
            let next = app.day_offset.get() - i64::from(delta);
            if next < 0 {
                return;
            }
            app.day_offset.set(next);
            app.selected_block.borrow_mut().take();
            request_refresh(&app);
        }
    });
    ui.on_day_mode_changed({
        let app = Rc::clone(app);
        move || repaint_day(&app)
    });
    ui.on_select_block({
        let app = Rc::clone(app);
        move |key| {
            *app.selected_block.borrow_mut() = Some(key.to_string());
            repaint_day(&app);
        }
    });
    ui.on_start_timer({
        let app = Rc::clone(app);
        move || start_timer(&app)
    });
    ui.on_stop_timer({
        let app = Rc::clone(app);
        move || match client().stop_timer() {
            Ok(_) => request_refresh(&app),
            Err(err) => set_message(&app, &err.to_string()),
        }
    });
    ui.on_save_timer({
        let app = Rc::clone(app);
        move || save_timer_edit(&app)
    });
    ui.on_edit_timer({
        let app = Rc::clone(app);
        move |key| edit_timer(&app, &key)
    });
    ui.on_delete_timer({
        let app = Rc::clone(app);
        move |key| {
            let Some(id) = parse_id(&key) else {
                return;
            };
            match client().delete_entry(id) {
                Ok(()) => request_refresh(&app),
                Err(err) => set_message(&app, &err.to_string()),
            }
        }
    });
    ui.on_timeline_changed({
        let app = Rc::clone(app);
        move || paint_timeline(&app)
    });
    ui.on_build_report({
        let app = Rc::clone(app);
        move || {
            paint_report(&app);
        }
    });
    ui.on_export_html({
        let app = Rc::clone(app);
        move || export_invoice(&app, true)
    });
    ui.on_export_text({
        let app = Rc::clone(app);
        move || export_invoice(&app, false)
    });
    ui.on_save_category({
        let app = Rc::clone(app);
        move || save_category(&app)
    });
    ui.on_edit_category({
        let app = Rc::clone(app);
        move |key| edit_category(&app, &key)
    });
    ui.on_delete_category({
        let app = Rc::clone(app);
        move |key| {
            let Some(id) = parse_id(&key) else {
                return;
            };
            match client().delete_category(id) {
                Ok(()) => request_refresh(&app),
                Err(err) => set_message(&app, &err.to_string()),
            }
        }
    });
    ui.on_save_rule({
        let app = Rc::clone(app);
        move || save_rule(&app)
    });
    ui.on_edit_rule({
        let app = Rc::clone(app);
        move |key| edit_rule(&app, &key)
    });
    ui.on_delete_rule({
        let app = Rc::clone(app);
        move |key| delete_rule(&app, &key, "categorization")
    });
    ui.on_edit_privacy({
        let app = Rc::clone(app);
        move |key| edit_privacy(&app, &key)
    });
    ui.on_delete_privacy({
        let app = Rc::clone(app);
        move |key| delete_rule(&app, &key, "privacy")
    });
    ui.on_app_autostart_changed({
        let app = Rc::clone(app);
        move || {
            if app.suppress.get() {
                return;
            }
            let Some(ui) = app.ui.upgrade() else {
                return;
            };
            let enabled = ui.get_app_autostart();
            if let Err(err) = paths::set_app_autostart(enabled, &current_exe()) {
                set_message(&app, &err.to_string());
                app.suppress.set(true);
                ui.set_app_autostart(!enabled);
                app.suppress.set(false);
            }
        }
    });
    ui.on_daemon_autostart_changed({
        let app = Rc::clone(app);
        move || {
            if app.suppress.get() {
                return;
            }
            let Some(ui) = app.ui.upgrade() else {
                return;
            };
            let enabled = ui.get_daemon_autostart();
            if let Err(err) = set_daemon_autostart(enabled) {
                set_message(&app, &err);
                app.suppress.set(true);
                ui.set_daemon_autostart(!enabled);
                app.suppress.set(false);
            }
        }
    });
    ui.on_quit({
        let app = Rc::clone(app);
        move || quit_app(&app)
    });
}

fn quit_app(app: &App) {
    stop_spawned(&app.supervisor);
    let _ = slint::quit_event_loop();
}

fn start_timer(app: &App) {
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    let description = ui.get_timer_description().to_string();
    let category = selected_category(app, ui.get_timer_category_index());
    match client().start_timer(&description, category) {
        Ok(_) => {
            app.editing_entry.borrow_mut().take();
            request_refresh(app);
        }
        Err(err) => set_message(app, &err.to_string()),
    }
}

fn save_timer_edit(app: &App) {
    let Some(entry) = app.editing_entry.borrow().clone() else {
        set_message(app, "Choose Edit on a timer entry first");
        return;
    };
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    let body = serde_json::json!({
        "description": ui.get_timer_description().to_string(),
        "category_id": selected_category(app, ui.get_timer_category_index()),
        "start_ts": entry.start_ts,
        "end_ts": entry.end_ts,
    });
    match client().update_entry(entry.id, &body) {
        Ok(_) => {
            app.editing_entry.borrow_mut().take();
            request_refresh(app);
        }
        Err(err) => set_message(app, &err.to_string()),
    }
}

fn edit_timer(app: &App, key: &str) {
    let Some(id) = parse_id(key) else {
        return;
    };
    let Some(chosen) = app
        .manuals
        .borrow()
        .iter()
        .find(|entry| entry.id == id)
        .cloned()
    else {
        return;
    };
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    ui.set_timer_description(chosen.description.clone().into());
    if let Some(category_id) = chosen.category_id {
        if let Some(index) = app
            .category_ids
            .borrow()
            .iter()
            .position(|value| *value == Some(category_id))
        {
            ui.set_timer_category_index(index as i32);
        }
    }
    *app.editing_entry.borrow_mut() = Some(chosen);
}

fn save_category(app: &App) {
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    let name = ui.get_category_name().trim().to_string();
    if name.is_empty() {
        set_message(app, "Category name is required");
        return;
    }
    let score = ui.get_category_score().parse::<i32>().unwrap_or(0);
    if !(-2..=2).contains(&score) {
        set_message(app, "Score must be from -2 to 2");
        return;
    }
    let color_text = ui.get_category_color();
    let color = {
        let trimmed = color_text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    };
    let body = api::NewCategory {
        name,
        productivity_score: score,
        color,
    };
    let id = app.editing_category.get();
    let result = if id >= 0 {
        client().update_category(id, &body)
    } else {
        client().create_category(&body)
    };
    match result {
        Ok(_) => {
            app.editing_category.set(-1);
            request_refresh(app);
        }
        Err(err) => set_message(app, &err.to_string()),
    }
}

fn edit_category(app: &App, key: &str) {
    let Some(id) = parse_id(key) else {
        return;
    };
    let Some(chosen) = app
        .categories
        .borrow()
        .iter()
        .find(|category| category.id == id)
        .cloned()
    else {
        return;
    };
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    ui.set_category_name(chosen.name.into());
    ui.set_category_score(chosen.productivity_score.to_string().into());
    ui.set_category_color(chosen.color.unwrap_or_default().into());
    app.editing_category.set(chosen.id);
}

fn save_rule(app: &App) {
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    let pattern = ui.get_rule_pattern().trim().to_string();
    if pattern.is_empty() {
        set_message(app, "Pattern is required");
        return;
    }
    let field = choice(ui.get_rule_field_index(), &RULE_FIELDS);
    let match_type = choice(ui.get_rule_match_index(), &RULE_MATCHES);
    let privacy = ui.get_rule_kind_index() == 1;
    let body = if privacy {
        serde_json::json!({
            "kind": "privacy",
            "action": choice(ui.get_rule_action_index(), &RULE_ACTIONS),
            "match_field": field,
            "match_type": match_type,
            "pattern": pattern,
        })
    } else {
        let Some(category_id) = selected_category(app, ui.get_rule_category_index()) else {
            set_message(app, "Choose a category for this rule");
            return;
        };
        serde_json::json!({
            "kind": "categorization",
            "category_id": category_id,
            "priority": ui.get_rule_priority().parse::<i32>().unwrap_or(50),
            "match_field": field,
            "match_type": match_type,
            "pattern": pattern,
        })
    };
    let id = app.editing_rule.get();
    let result = if id >= 0 {
        client().update_rule(id, &body)
    } else {
        client().create_rule(&body)
    };
    match result {
        Ok(_) => {
            app.editing_rule.set(-1);
            request_refresh(app);
        }
        Err(err) => set_message(app, &err.to_string()),
    }
}

fn edit_rule(app: &App, key: &str) {
    let Some(id) = parse_id(key) else {
        return;
    };
    let Some(chosen) = app
        .rules
        .borrow()
        .iter()
        .find(|rule| rule.id == id)
        .cloned()
    else {
        return;
    };
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    ui.set_rule_kind_index(0);
    ui.set_rule_pattern(chosen.pattern.into());
    ui.set_rule_priority(chosen.priority.to_string().into());
    ui.set_rule_field_index(index_of(&RULE_FIELDS, &chosen.match_field));
    ui.set_rule_match_index(index_of(&RULE_MATCHES, &chosen.match_type));
    if let Some(index) = app
        .category_ids
        .borrow()
        .iter()
        .position(|value| *value == Some(chosen.category_id))
    {
        ui.set_rule_category_index(index as i32);
    }
    app.editing_rule.set(chosen.id);
}

fn edit_privacy(app: &App, key: &str) {
    let Some(id) = parse_id(key) else {
        return;
    };
    let Some(chosen) = app
        .privacy
        .borrow()
        .iter()
        .find(|rule| rule.id == id)
        .cloned()
    else {
        return;
    };
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    ui.set_rule_kind_index(1);
    ui.set_rule_pattern(chosen.pattern.into());
    ui.set_rule_field_index(index_of(&RULE_FIELDS, &chosen.match_field));
    ui.set_rule_match_index(index_of(&RULE_MATCHES, &chosen.match_type));
    ui.set_rule_action_index(index_of(&RULE_ACTIONS, &chosen.action));
    app.editing_rule.set(chosen.id);
}

fn delete_rule(app: &App, key: &str, kind: &str) {
    let Some(id) = parse_id(key) else {
        return;
    };
    match client().delete_rule(id, kind) {
        Ok(()) => request_refresh(app),
        Err(err) => set_message(app, &err.to_string()),
    }
}

fn paint_report(app: &App) -> bool {
    let Some(ui) = app.ui.upgrade() else {
        return false;
    };
    let mut entries = app.spans.borrow().clone();
    entries.extend(app.manuals.borrow().iter().filter_map(manual_span));
    let source = match ui.get_source_index() {
        0 => ReportSource::Manual,
        1 => ReportSource::Automatic,
        _ => ReportSource::Combined,
    };
    let group = match ui.get_group_index() {
        1 => GroupBy::Day,
        2 => GroupBy::App,
        _ => GroupBy::Category,
    };
    let rounding = match ui.get_rounding_index() {
        1 => RoundingPolicy::Up5m,
        2 => RoundingPolicy::Up6m,
        3 => RoundingPolicy::Up15m,
        4 => RoundingPolicy::Nearest15m,
        _ => RoundingPolicy::Exact,
    };
    let built = report::build_report(&entries, source, group, rounding, ui.get_productive_only());
    let rate = ui.get_hourly_rate().parse::<f64>().unwrap_or(0.0);
    let client_name = ui.get_client_name().to_string();
    let plain = report::invoice_plain("Time invoice", &client_name, &built, rate);
    let html = report::invoice_html("Time invoice", &client_name, &built, rate);
    ui.set_report_text(plain.clone().into());
    *app.invoice_plain.borrow_mut() = plain;
    *app.invoice_html.borrow_mut() = html;
    true
}

fn export_invoice(app: &App, html: bool) {
    if (app.invoice_html.borrow().is_empty() || app.invoice_plain.borrow().is_empty())
        && !paint_report(app)
    {
        return;
    }
    let name = if html { "invoice.html" } else { "invoice.txt" };
    let path = paths::data_dir().join(name);
    let body = if html {
        app.invoice_html.borrow().clone()
    } else {
        app.invoice_plain.borrow().clone()
    };
    match paths::write_private(&path, body.as_bytes()) {
        Ok(()) => set_message(app, &format!("Wrote {}", path.display())),
        Err(err) => set_message(app, &format!("Could not write {}: {err}", path.display())),
    }
}

fn apply(app: &App, snapshot: Snapshot) {
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    if snapshot.online {
        ui.set_status_text("Live".into());
        ui.set_status_brush(slint::Brush::SolidColor(slint::Color::from_rgb_u8(
            0x34, 0xD3, 0x99,
        )));
    } else {
        ui.set_status_text("Offline".into());
        ui.set_status_brush(slint::Brush::SolidColor(slint::Color::from_rgb_u8(
            0xE0, 0x6C, 0x75,
        )));
    }
    if let Some(error) = snapshot.error.as_deref() {
        ui.set_message(error.into());
    }
    ui.set_active_label(format!("Active {}", format_clock(snapshot.active_secs)).into());
    ui.set_afk_label(format!("AFK {}", format_clock(snapshot.afk_secs)).into());
    ui.set_pulse_label(format!("Pulse {:.0}", snapshot.pulse).into());
    ui.set_current_app(snapshot.current_app.into());
    ui.set_capability(snapshot.capability.into());
    *app.spans.borrow_mut() = snapshot.timeline;
    *app.manuals.borrow_mut() = snapshot.manuals.clone();
    *app.categories.borrow_mut() = snapshot.categories.clone();
    *app.rules.borrow_mut() = snapshot.rules.clone();
    *app.privacy.borrow_mut() = snapshot.privacy.clone();
    *app.day_entries.borrow_mut() = snapshot.day_entries;
    app.day_start.set(snapshot.day_start);
    app.now.set(snapshot.now);

    ui.set_category_bars(string_model(
        snapshot
            .bars
            .iter()
            .map(|(name, secs)| format!("{name}  {}", format_clock(*secs)))
            .collect(),
    ));
    fill_choices(&ui, app, &snapshot.categories);
    fill_categories(&ui, &snapshot.categories);
    fill_rules(&ui, &snapshot.rules);
    fill_privacy(&ui, &snapshot.privacy);
    fill_timer(&ui, snapshot.active_timer.as_ref(), &snapshot.manuals);
    paint_timeline(app);
    fill_recent(&ui, app);
    repaint_day(app);
}

fn fill_recent(ui: &MainWindow, app: &App) {
    let merged = merge::filter_timeline(&app.spans.borrow(), false, None, None);
    let lines = merged
        .iter()
        .rev()
        .take(8)
        .map(|entry| {
            format!(
                "{}  {}  {}",
                entry.app_name,
                entry.category_name,
                format_clock(entry.duration_secs)
            )
        })
        .collect();
    ui.set_recent_lines(string_model(lines));
}

fn paint_timeline(app: &App) {
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    let labels = timeline_labels(app);
    let category = labels
        .get(ui.get_timeline_category_index() as usize)
        .filter(|value| value.as_str() != "All")
        .cloned();
    let search = ui.get_timeline_search().to_string();
    let needle = if search.trim().is_empty() {
        None
    } else {
        Some(search.as_str())
    };
    let merged = merge::filter_timeline(
        &app.spans.borrow(),
        ui.get_show_afk(),
        category.as_deref(),
        needle,
    );
    let lines = merged
        .iter()
        .rev()
        .map(|entry| {
            format!(
                "{}  {}  {}  {}",
                entry.app_name,
                entry.category_name,
                entry.window_title.as_deref().unwrap_or(""),
                format_clock(entry.duration_secs)
            )
        })
        .collect();
    ui.set_timeline_lines(string_model(lines));
}

fn timeline_labels(app: &App) -> Vec<String> {
    let mut labels = vec!["All".to_string()];
    for category in app.categories.borrow().iter() {
        labels.push(category.name.clone());
    }
    labels
}

fn fill_choices(ui: &MainWindow, app: &App, categories: &[Category]) {
    let mut ids = vec![None];
    let mut names = vec!["None".to_string()];
    let mut timeline = vec!["All".to_string()];
    for category in categories {
        ids.push(Some(category.id));
        names.push(category.name.clone());
        timeline.push(category.name.clone());
    }
    let timer_index = ui.get_timer_category_index();
    let rule_index = ui.get_rule_category_index();
    let timeline_index = ui.get_timeline_category_index();
    *app.category_ids.borrow_mut() = ids;
    ui.set_timer_categories(string_model(names.clone()));
    ui.set_rule_categories(string_model(names));
    ui.set_timeline_categories(string_model(timeline.clone()));
    if (timer_index as usize) < app.category_ids.borrow().len() {
        ui.set_timer_category_index(timer_index);
    }
    if (rule_index as usize) < app.category_ids.borrow().len() {
        ui.set_rule_category_index(rule_index);
    }
    if (timeline_index as usize) < timeline.len() {
        ui.set_timeline_category_index(timeline_index);
    }
}

fn fill_categories(ui: &MainWindow, categories: &[Category]) {
    let rows = categories
        .iter()
        .map(|category| {
            row(
                category.id.to_string(),
                format!(
                    "{}  {}  {}",
                    category.name,
                    category.productivity_score,
                    category.color.as_deref().unwrap_or("")
                ),
            )
        })
        .collect();
    ui.set_category_rows(row_model(rows));
}

fn fill_rules(ui: &MainWindow, rules: &[api::CategorizationRule]) {
    let rows = rules
        .iter()
        .map(|rule| {
            row(
                rule.id.to_string(),
                format!(
                    "{}  {} {}  p{}",
                    rule.pattern, rule.match_field, rule.match_type, rule.priority
                ),
            )
        })
        .collect();
    ui.set_rule_rows(row_model(rows));
}

fn fill_privacy(ui: &MainWindow, rules: &[api::PrivacyRule]) {
    let rows = rules
        .iter()
        .map(|rule| {
            row(
                rule.id.to_string(),
                format!(
                    "{}  {} {}  {}",
                    rule.pattern, rule.match_field, rule.match_type, rule.action
                ),
            )
        })
        .collect();
    ui.set_privacy_rows(row_model(rows));
}

fn fill_timer(ui: &MainWindow, active: Option<&ManualEntry>, entries: &[ManualEntry]) {
    if let Some(active) = active {
        ui.set_timer_status(
            format!(
                "Running  {}  {}",
                active.description,
                format_clock(active.duration_secs)
            )
            .into(),
        );
    } else {
        ui.set_timer_status("Timer stopped".into());
    }
    let rows = entries
        .iter()
        .map(|entry| {
            row(
                entry.id.to_string(),
                format!(
                    "{}  {}  {}",
                    entry.description,
                    entry.category_name.as_deref().unwrap_or(""),
                    format_clock(entry.duration_secs)
                ),
            )
        })
        .collect();
    ui.set_timer_rows(row_model(rows));
}

fn repaint_day(app: &App) {
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    let mode = if ui.get_day_mode_index() == 1 {
        DayViewMode::Hourly
    } else {
        DayViewMode::SmartChunks
    };
    let entries = app.day_entries.borrow();
    let built = day::build(
        &entries,
        app.day_start.get(),
        app.now.get(),
        mode,
        local_offset(),
    );
    ui.set_day_title(day_title(built.day_start_ts, local_offset()).into());
    let metrics = &built.metrics;
    let peak = metrics
        .peak_hour
        .map(|hour| format!("{hour:02}:00"))
        .unwrap_or_else(|| "—".to_string());
    ui.set_day_metrics(
        format!(
            "{}\n{}\nActive {} · Deep focus {} · Fragmented {} · Breaks {} · Pulse {:.0} · Peak {peak}",
            metrics.momentum.headline,
            metrics.momentum.detail,
            day::format_duration(metrics.total_active_secs),
            day::format_duration(metrics.deep_focus_secs),
            day::format_duration(metrics.fragmented_secs),
            day::format_duration(metrics.break_secs),
            metrics.pulse,
        )
        .into(),
    );
    let mut hours = String::new();
    for bucket in &built.hourly_buckets {
        if bucket.active_secs > 0 {
            hours.push_str(&format!(
                "{:02} {}  ",
                bucket.hour,
                day::format_duration(bucket.active_secs)
            ));
        }
    }
    ui.set_day_hours(hours.into());
    let rows = built
        .blocks
        .iter()
        .map(|block| row(block.id.clone(), block_line(block)))
        .collect();
    ui.set_day_blocks(row_model(rows));
    let selected = app.selected_block.borrow().clone();
    let detail_block = selected.as_deref().and_then(|id| {
        built
            .blocks
            .iter()
            .find(|block| block.id == id && block.kind != DayBlockKind::AfkBreak)
    });
    let detail_block = detail_block.or_else(|| {
        built
            .blocks
            .iter()
            .rev()
            .find(|block| block.kind != DayBlockKind::AfkBreak)
    });
    ui.set_day_detail(detail_block.map(block_detail).unwrap_or_default().into());
}

fn block_line(block: &DayBlock) -> String {
    let kind = match block.kind {
        DayBlockKind::Focus => "Focus",
        DayBlockKind::Fragmented => "Fragmented",
        DayBlockKind::AfkBreak => "Break",
    };
    format!(
        "{kind}  {}  {}  {}",
        block.title,
        day::format_duration(block.duration_secs),
        block.subtitle
    )
}

fn block_detail(block: &DayBlock) -> String {
    let mut lines = vec![
        format!(
            "{} · {}",
            block.title,
            day::format_duration(block.duration_secs)
        ),
        block.subtitle.clone(),
    ];
    for app in &block.apps {
        lines.push(format!(
            "{}  {}  {}",
            app.app_name,
            day::format_duration(app.duration_secs),
            app.top_title.as_deref().unwrap_or("")
        ));
    }
    lines.join("\n")
}

fn day_title(day_start: i64, offset_secs: i32) -> String {
    let (today, _) = report::current_today_bounds();
    let label = chrono::Utc
        .timestamp_opt(day_start + i64::from(offset_secs), 0)
        .single()
        .map(|dt| dt.format("%a, %b %d").to_string())
        .unwrap_or_else(|| "Day".to_string());
    if day_start == today {
        format!("Today · {label}")
    } else if day_start == today - 86_400 {
        format!("Yesterday · {label}")
    } else {
        label
    }
}

fn request_refresh(app: &App) {
    let Some(ui) = app.ui.upgrade() else {
        return;
    };
    if app.supervisor.busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let range = ui.get_range_index();
    let offset = app.day_offset.get();
    let tx = app.tx.clone();
    let supervisor = Arc::clone(&app.supervisor);
    std::thread::spawn(move || {
        let _guard = Busy(Arc::clone(&supervisor));
        let snapshot = collect(&supervisor, range, offset);
        let _ = tx.send(UiEvent::Data(Box::new(snapshot)));
    });
}

fn bounds(which: i32) -> (i64, i64) {
    let (start, now) = report::current_today_bounds();
    match which {
        1 => (now - 7 * 86_400, now),
        2 => (now - 30 * 86_400, now),
        _ => (start, now),
    }
}

fn day_window(offset: i64) -> (i64, i64, i64) {
    let (today, now) = report::current_today_bounds();
    let start = today - offset.max(0) * 86_400;
    let end = start + 86_400;
    let to = if end < now { end } else { now };
    (start, to, now)
}

fn collect(supervisor: &Supervisor, range: i32, day_offset: i64) -> Snapshot {
    let (from, to) = bounds(range);
    let (day_start, day_to, now) = day_window(day_offset);
    let mut snapshot = empty_snapshot(day_start, now);
    let probe = api::Client::with_timeout(BASE, paths::read_token(), Duration::from_secs(2));
    if probe.health().is_err() {
        ensure_daemon(supervisor);
        snapshot.error = Some("Daemon is not reachable. Starting it.".to_string());
        return snapshot;
    }
    snapshot.online = true;
    let api = client();
    match api.status() {
        Ok(status) => {
            snapshot.current_app = status
                .current_app_name
                .unwrap_or_else(|| "No focused app yet".to_string());
            snapshot.capability = capability_text(status.accessibility_granted);
        }
        Err(err) => snapshot.error = Some(err.to_string()),
    }
    if let Ok(summary) = api.summary(from, to) {
        snapshot.active_secs = summary.total_active_secs;
        snapshot.afk_secs = summary.total_afk_secs;
        snapshot.pulse = summary.productivity_pulse;
        snapshot.bars = summary
            .by_category
            .into_iter()
            .map(|row| (row.category_name, row.duration_secs))
            .collect();
    }
    if let Ok(timeline) = api.timeline(from, to, true) {
        snapshot.timeline = timeline;
    }
    if let Ok(day_entries) = api.timeline(day_start, day_to, true) {
        snapshot.day_entries = day_entries;
    }
    if let Ok(categories) = api.categories() {
        snapshot.categories = categories;
    }
    if let Ok(rules) = api.rules() {
        snapshot.rules = rules.categorization_rules;
        snapshot.privacy = rules.privacy_rules;
    }
    if let Ok(timer) = api.timer() {
        snapshot.active_timer = timer.active;
        snapshot.manuals = timer.entries;
    }
    snapshot
}

fn empty_snapshot(day_start: i64, now: i64) -> Snapshot {
    Snapshot {
        online: false,
        current_app: "No focused app yet".to_string(),
        capability: "Collector: daemon offline.".to_string(),
        active_secs: 0,
        afk_secs: 0,
        pulse: 0.0,
        bars: Vec::new(),
        timeline: Vec::new(),
        categories: Vec::new(),
        rules: Vec::new(),
        privacy: Vec::new(),
        manuals: Vec::new(),
        active_timer: None,
        day_entries: Vec::new(),
        day_start,
        now,
        error: None,
    }
}

fn current_exe() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("time-desktop"))
}

fn ensure_daemon(supervisor: &Supervisor) {
    let mut slot = supervisor
        .child
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    if let Some(child) = slot.as_mut() {
        if child.try_wait().ok().flatten().is_none() {
            return;
        }
    }
    let daemon = paths::locate_daemon(&current_exe());
    if let Ok(child) = paths::daemon_command(&daemon, &paths::data_dir()).spawn() {
        *slot = Some(child);
    }
}

fn stop_spawned(supervisor: &Supervisor) {
    let mut slot = supervisor
        .child
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    if let Some(mut child) = slot.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn set_daemon_autostart(enabled: bool) -> Result<(), String> {
    let subcommand = if enabled { "start" } else { "stop" };
    let flag = if enabled {
        "--install-autostart"
    } else {
        "--uninstall-autostart"
    };
    let status = std::process::Command::new(paths::locate_daemon(&current_exe()))
        .arg("--data-dir")
        .arg(paths::data_dir())
        .arg(subcommand)
        .arg(flag)
        .status()
        .map_err(|err| err.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("time {subcommand} {flag} exited with {status}"))
    }
}

fn client() -> api::Client {
    api::Client::new(BASE, paths::read_token())
}

fn set_message(app: &App, text: &str) {
    if let Some(ui) = app.ui.upgrade() {
        ui.set_message(text.into());
    }
}

fn selected_category(app: &App, index: i32) -> Option<i64> {
    app.category_ids
        .borrow()
        .get(index as usize)
        .copied()
        .flatten()
}

fn choice<'a>(index: i32, options: &'a [&str]) -> &'a str {
    options.get(index as usize).copied().unwrap_or(options[0])
}

fn index_of(options: &[&str], wanted: &str) -> i32 {
    options
        .iter()
        .position(|value| *value == wanted)
        .unwrap_or(0) as i32
}

fn parse_id(key: &str) -> Option<i64> {
    key.parse().ok()
}

fn manual_span(entry: &ManualEntry) -> Option<TimelineEntry> {
    let end = entry.end_ts?;
    Some(TimelineEntry {
        id: entry.id,
        start_ts: entry.start_ts,
        end_ts: end,
        duration_secs: entry.duration_secs,
        app_name: if entry.description.is_empty() {
            "Manual".to_string()
        } else {
            entry.description.clone()
        },
        window_title: None,
        bundle_id: None,
        category_name: entry.category_name.clone().unwrap_or_default(),
        category_color: entry.category_color.clone(),
        productivity_score: 1,
        is_afk: false,
        is_manual: true,
    })
}

fn format_clock(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60)
}

fn local_offset() -> i32 {
    chrono::Local::now().offset().local_minus_utc()
}

fn row(key: impl Into<SharedString>, text: impl Into<SharedString>) -> Row {
    Row {
        key: key.into(),
        text: text.into(),
    }
}

fn row_model(rows: Vec<Row>) -> ModelRc<Row> {
    ModelRc::new(VecModel::from(rows))
}

fn string_model(lines: Vec<String>) -> ModelRc<SharedString> {
    let values: Vec<SharedString> = lines.into_iter().map(SharedString::from).collect();
    ModelRc::new(VecModel::from(values))
}

fn settings_hint() -> &'static str {
    #[cfg(windows)]
    {
        "Windows reads the foreground window. Elevated apps fall back to the app name when the process cannot be opened. Run at login writes Startup\\TimeDesktop.cmd. The daemon's login script stays Time.cmd."
    }
    #[cfg(target_os = "linux")]
    {
        "GNOME window titles need the Time Shell extension. Copy apps/linux/gnome-extension to ~/.local/share/gnome-shell/extensions/time-tracker@time.local and enable Time. X11 and wlroots compositors report the focused window without it."
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        "This window talks to the daemon on 127.0.0.1. Linux and Windows builds supervise a bundled time binary and stop only the child they spawn."
    }
}

fn capability_text(granted: bool) -> String {
    #[cfg(windows)]
    {
        if granted {
            "Collector: foreground window titles are available.".to_string()
        } else {
            "Collector: app-level fallback.".to_string()
        }
    }
    #[cfg(target_os = "linux")]
    {
        if granted {
            "Collector: window titles are available.".to_string()
        } else {
            "Collector: app-level fallback. Window titles need X11, a wlroots compositor, or the GNOME extension.".to_string()
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = granted;
        "Collector: waiting for the daemon.".to_string()
    }
}

#[cfg(target_os = "linux")]
fn spawn_tray(tx: std::sync::mpsc::Sender<UiEvent>) {
    ksni::TrayService::new(TimeTray { tx }).spawn();
}

#[cfg(target_os = "linux")]
struct TimeTray {
    tx: std::sync::mpsc::Sender<UiEvent>,
}

#[cfg(target_os = "linux")]
impl ksni::Tray for TimeTray {
    fn id(&self) -> String {
        "time".to_string()
    }

    fn title(&self) -> String {
        "Time".to_string()
    }

    fn icon_name(&self) -> String {
        "preferences-system-time-symbolic".to_string()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.send(UiEvent::Show);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        vec![
            tray_item("Show", |tray| {
                let _ = tray.tx.send(UiEvent::Show);
            }),
            tray_item("Start daemon", |tray| {
                let _ = tray.tx.send(UiEvent::StartDaemon);
            }),
            tray_item("Quit", |tray| {
                let _ = tray.tx.send(UiEvent::Quit);
            }),
        ]
    }
}

#[cfg(target_os = "linux")]
fn tray_item(label: &str, activate: impl Fn(&mut TimeTray) + 'static) -> ksni::MenuItem<TimeTray> {
    ksni::menu::StandardItem {
        label: label.to_string(),
        activate: Box::new(activate),
        ..Default::default()
    }
    .into()
}

struct Busy(Arc<Supervisor>);

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release);
    }
}
