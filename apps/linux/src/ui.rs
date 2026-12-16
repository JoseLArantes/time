use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gtk4 as gtk;
use gtk4::glib;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::api::{self, Category, ManualEntry};
use crate::merge::{self, TimelineEntry};
use crate::paths;
use crate::report::{self, GroupBy, ReportSource, RoundingPolicy};

const BASE: &str = "http://127.0.0.1:5600";
const CSS: &str = "
window, window.background { background: #060709; color: #e8e6e3; }
.gold { color: #E8B86D; font-weight: 600; }
.online { color: #34D399; }
.offline { color: #E06C75; }
";

enum UiEvent {
    Show,
    StartDaemon,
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
    error: Option<String>,
}

struct Supervisor {
    child: Mutex<Option<std::process::Child>>,
    busy: AtomicBool,
}

struct Ui {
    window: adw::ApplicationWindow,
    dot: gtk::Label,
    message: gtk::Label,
    active: gtk::Label,
    afk: gtk::Label,
    pulse: gtk::Label,
    current_app: gtk::Label,
    category_box: gtk::Box,
    recent_box: gtk::Box,
    timer_active: gtk::Label,
    timer_rows: gtk::Box,
    timeline_rows: gtk::Box,
    category_rows: gtk::Box,
    rule_rows: gtk::Box,
    privacy_rows: gtk::Box,
    capability: gtk::Label,
    report_buffer: gtk::TextBuffer,
    range: gtk::DropDown,
    timeline_category: gtk::DropDown,
    timeline_search: gtk::Entry,
    timeline_afk: gtk::CheckButton,
    timer_description: gtk::Entry,
    timer_category: gtk::DropDown,
    source: gtk::DropDown,
    group: gtk::DropDown,
    rounding: gtk::DropDown,
    productive: gtk::CheckButton,
    rate: gtk::Entry,
    client_name: gtk::Entry,
    rule_kind: gtk::DropDown,
    rule_field: gtk::DropDown,
    rule_match: gtk::DropDown,
    rule_pattern: gtk::Entry,
    rule_priority: gtk::Entry,
    rule_category: gtk::DropDown,
    rule_action: gtk::DropDown,
    category_name: gtk::Entry,
    category_score: gtk::Entry,
    category_color: gtk::Entry,
    app_switch: gtk::Switch,
    daemon_switch: gtk::Switch,
    category_ids: RefCell<Vec<Option<i64>>>,
    spans: RefCell<Vec<TimelineEntry>>,
    manuals: RefCell<Vec<ManualEntry>>,
    editing_entry: RefCell<Option<ManualEntry>>,
    editing_category: Cell<i64>,
    editing_rule: Cell<i64>,
    invoice_plain: RefCell<String>,
    invoice_html: RefCell<String>,
    supervisor: Arc<Supervisor>,
    tx: std::sync::mpsc::Sender<UiEvent>,
}

pub fn run() {
    let application = adw::Application::new(
        Some("com.time.tracker.App"),
        gtk::gio::ApplicationFlags::empty(),
    );
    application.connect_activate(build);
    application.run();
}

fn build(app: &adw::Application) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let supervisor = Arc::new(Supervisor {
        child: Mutex::new(None),
        busy: AtomicBool::new(false),
    });
    let ui = Rc::new(assemble(app, tx.clone(), Arc::clone(&supervisor)));
    wire(&ui);
    spawn_tray(tx);
    let poll_ui = Rc::clone(&ui);
    let poll_app = app.clone();
    glib::timeout_add_local(Duration::from_millis(200), move || {
        while let Ok(event) = rx.try_recv() {
            match event {
                UiEvent::Show => poll_ui.window.present(),
                UiEvent::StartDaemon => ensure_daemon(&poll_ui.supervisor),
                UiEvent::Quit => poll_app.quit(),
                UiEvent::Data(snapshot) => apply(&poll_ui, *snapshot),
            }
        }
        glib::ControlFlow::Continue
    });
    let tick = Rc::clone(&ui);
    glib::timeout_add_local(Duration::from_secs(5), move || {
        request_refresh(&tick);
        glib::ControlFlow::Continue
    });
    let shutdown = Arc::clone(&supervisor);
    app.connect_shutdown(move |_| stop_spawned(&shutdown));
    request_refresh(&ui);
    ui.window.present();
}

fn label(text: &str) -> gtk::Label {
    let widget = gtk::Label::new(Some(text));
    widget.set_xalign(0.0);
    widget.set_wrap(true);
    widget
}

fn heading(text: &str) -> gtk::Label {
    let widget = label(text);
    widget.add_css_class("gold");
    widget
}

fn switch_row(title: &str, switch: &gtk::Switch) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let caption = label(title);
    caption.set_hexpand(true);
    row.append(&caption);
    row.append(switch);
    row
}

fn section(title: &str, children: &[&gtk::Widget]) -> gtk::ScrolledWindow {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    body.set_margin_top(16);
    body.set_margin_bottom(16);
    body.set_margin_start(16);
    body.set_margin_end(16);
    body.append(&heading(title));
    for child in children {
        body.append(*child);
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_child(Some(&body));
    scroll
}

fn named_button(name: &str, caption: &str) -> gtk::Button {
    let button = gtk::Button::with_label(caption);
    button.set_widget_name(name);
    button
}

fn button_row(buttons: &[&gtk::Button]) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    for button in buttons {
        row.append(*button);
    }
    row
}

fn assemble(
    app: &adw::Application,
    tx: std::sync::mpsc::Sender<UiEvent>,
    supervisor: Arc<Supervisor>,
) -> Ui {
    let window = adw::ApplicationWindow::new(app);
    window.set_title(Some("Time"));
    window.set_default_size(1080, 720);
    let dot = label("Offline");
    dot.add_css_class("offline");
    let brand = heading("Time");
    let brand_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    brand_box.append(&brand);
    brand_box.append(&dot);
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&brand_box));
    let message = label("");
    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    let sidebar = gtk::StackSidebar::new();
    sidebar.set_stack(&stack);

    let active = label("Active 0h 0m");
    let afk = label("AFK 0h 0m");
    let pulse = label("Pulse 0");
    let current_app = label("No focused app yet");
    let category_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let recent_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let overview = section(
        "Overview",
        &[
            active.upcast_ref(),
            afk.upcast_ref(),
            pulse.upcast_ref(),
            current_app.upcast_ref(),
            heading("Categories").upcast_ref(),
            category_box.upcast_ref(),
            heading("Recent").upcast_ref(),
            recent_box.upcast_ref(),
        ],
    );

    let timer_active = label("Timer stopped");
    let timer_description = gtk::Entry::new();
    timer_description.set_placeholder_text(Some("What are you doing?"));
    let timer_category = gtk::DropDown::from_strings(&["None"]);
    let start = named_button("timer-start", "Start");
    let stop = named_button("timer-stop", "Stop");
    let save_timer = named_button("timer-save", "Save edit");
    let timer_buttons = button_row(&[&start, &stop, &save_timer]);
    let timer_rows = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let timer = section(
        "Timer",
        &[
            timer_active.upcast_ref(),
            timer_description.upcast_ref(),
            timer_category.upcast_ref(),
            timer_buttons.upcast_ref(),
            timer_rows.upcast_ref(),
        ],
    );

    let range = gtk::DropDown::from_strings(&["Today", "7 days", "30 days"]);
    let timeline_category = gtk::DropDown::from_strings(&["All"]);
    let timeline_search = gtk::Entry::new();
    timeline_search.set_placeholder_text(Some("Search"));
    let timeline_afk = gtk::CheckButton::with_label("Show AFK");
    let timeline_rows = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let timeline = section(
        "Timeline",
        &[
            range.upcast_ref(),
            timeline_category.upcast_ref(),
            timeline_search.upcast_ref(),
            timeline_afk.upcast_ref(),
            timeline_rows.upcast_ref(),
        ],
    );

    let source = gtk::DropDown::from_strings(&["Manual", "Automatic", "Combined"]);
    source.set_selected(2);
    let group = gtk::DropDown::from_strings(&["Category", "Day", "App"]);
    let rounding =
        gtk::DropDown::from_strings(&["Exact", "Up 5m", "Up 6m", "Up 15m", "Nearest 15m"]);
    let productive = gtk::CheckButton::with_label("Productive only");
    let rate = gtk::Entry::new();
    rate.set_placeholder_text(Some("Hourly rate"));
    let client_name = gtk::Entry::new();
    client_name.set_placeholder_text(Some("Client"));
    let build_report = named_button("report-build", "Build");
    let export_html = named_button("report-html", "Export HTML");
    let print = named_button("report-print", "Print");
    let report_buttons = button_row(&[&build_report, &export_html, &print]);
    let report_view = gtk::TextView::new();
    report_view.set_editable(false);
    report_view.set_wrap_mode(gtk::WrapMode::Word);
    let report_buffer = report_view.buffer();
    let reports = section(
        "Reports",
        &[
            source.upcast_ref(),
            group.upcast_ref(),
            rounding.upcast_ref(),
            productive.upcast_ref(),
            rate.upcast_ref(),
            client_name.upcast_ref(),
            report_buttons.upcast_ref(),
            report_view.upcast_ref(),
        ],
    );

    let category_name = gtk::Entry::new();
    category_name.set_placeholder_text(Some("Category name"));
    let category_score = gtk::Entry::new();
    category_score.set_placeholder_text(Some("Score -2 to 2"));
    let category_color = gtk::Entry::new();
    category_color.set_placeholder_text(Some("#E8B86D"));
    let save_category = named_button("category-save", "Save category");
    let category_buttons = button_row(&[&save_category]);
    let category_rows = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let categories = section(
        "Categories",
        &[
            category_name.upcast_ref(),
            category_score.upcast_ref(),
            category_color.upcast_ref(),
            category_buttons.upcast_ref(),
            category_rows.upcast_ref(),
        ],
    );

    let rule_kind = gtk::DropDown::from_strings(&["Categorization", "Privacy"]);
    let rule_field =
        gtk::DropDown::from_strings(&["app_name", "bundle_id", "window_title", "domain"]);
    let rule_match = gtk::DropDown::from_strings(&["contains", "exact", "regex"]);
    let rule_pattern = gtk::Entry::new();
    rule_pattern.set_placeholder_text(Some("Pattern"));
    let rule_priority = gtk::Entry::new();
    rule_priority.set_text("50");
    let rule_category = gtk::DropDown::from_strings(&["None"]);
    let rule_action = gtk::DropDown::from_strings(&["ignore", "redact_title"]);
    let save_rule = named_button("rule-save", "Save rule");
    let rule_buttons = button_row(&[&save_rule]);
    let rule_rows = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let privacy_rows = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let rules = section(
        "Rules & Privacy",
        &[
            rule_kind.upcast_ref(),
            rule_field.upcast_ref(),
            rule_match.upcast_ref(),
            rule_pattern.upcast_ref(),
            rule_priority.upcast_ref(),
            rule_category.upcast_ref(),
            rule_action.upcast_ref(),
            rule_buttons.upcast_ref(),
            heading("Categorization").upcast_ref(),
            rule_rows.upcast_ref(),
            heading("Privacy").upcast_ref(),
            privacy_rows.upcast_ref(),
        ],
    );

    let capability = label("Collector: waiting for the daemon");
    let hint = label("GNOME window titles need the Time Shell extension. Copy apps/linux/gnome-extension to ~/.local/share/gnome-shell/extensions/time-tracker@time.local and enable Time. X11 and wlroots compositors report the focused window without it. Idle and lock still update when Mutter, the screensaver, or logind answers.");
    let data_dir = label(&format!("Data directory  {}", paths::data_dir().display()));
    let token = label(&format!("Token  {}", paths::token_path().display()));
    let app_switch = gtk::Switch::new();
    app_switch.set_active(paths::app_autostart_enabled());
    let daemon_switch = gtk::Switch::new();
    daemon_switch.set_active(daemon_autostart_enabled());
    let settings = section(
        "Settings",
        &[
            data_dir.upcast_ref(),
            token.upcast_ref(),
            capability.upcast_ref(),
            hint.upcast_ref(),
            switch_row("Run app at login", &app_switch).upcast_ref(),
            switch_row("Run daemon at login", &daemon_switch).upcast_ref(),
        ],
    );

    stack.add_titled(&overview, Some("overview"), "Overview");
    stack.add_titled(&timer, Some("timer"), "Timer");
    stack.add_titled(&timeline, Some("timeline"), "Timeline");
    stack.add_titled(&reports, Some("reports"), "Reports");
    stack.add_titled(&categories, Some("categories"), "Categories");
    stack.add_titled(&rules, Some("rules"), "Rules & Privacy");
    stack.add_titled(&settings, Some("settings"), "Settings");

    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.append(&sidebar);
    body.append(&stack);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&header);
    root.append(&message);
    root.append(&body);
    window.set_content(Some(&root));

    Ui {
        window,
        dot,
        message,
        active,
        afk,
        pulse,
        current_app,
        category_box,
        recent_box,
        timer_active,
        timer_rows,
        timeline_rows,
        category_rows,
        rule_rows,
        privacy_rows,
        capability,
        report_buffer,
        range,
        timeline_category,
        timeline_search,
        timeline_afk,
        timer_description,
        timer_category,
        source,
        group,
        rounding,
        productive,
        rate,
        client_name,
        rule_kind,
        rule_field,
        rule_match,
        rule_pattern,
        rule_priority,
        rule_category,
        rule_action,
        category_name,
        category_score,
        category_color,
        app_switch,
        daemon_switch,
        category_ids: RefCell::new(Vec::new()),
        spans: RefCell::new(Vec::new()),
        manuals: RefCell::new(Vec::new()),
        editing_entry: RefCell::new(None),
        editing_category: Cell::new(-1),
        editing_rule: Cell::new(-1),
        invoice_plain: RefCell::new(String::new()),
        invoice_html: RefCell::new(String::new()),
        supervisor,
        tx,
    }
}

fn wire(ui: &Rc<Ui>) {
    on_click(&ui.window, "timer-start", {
        let ui = Rc::clone(ui);
        move || {
            let description = ui.timer_description.text();
            let category = selected_category(&ui.category_ids, &ui.timer_category);
            match client().start_timer(description.as_str(), category) {
                Ok(_) => {
                    ui.editing_entry.borrow_mut().take();
                    request_refresh(&ui);
                }
                Err(err) => ui.message.set_label(&err.to_string()),
            }
        }
    });
    on_click(&ui.window, "timer-stop", {
        let ui = Rc::clone(ui);
        move || match client().stop_timer() {
            Ok(_) => request_refresh(&ui),
            Err(err) => ui.message.set_label(&err.to_string()),
        }
    });
    on_click(&ui.window, "timer-save", {
        let ui = Rc::clone(ui);
        move || save_timer_edit(&ui)
    });
    on_click(&ui.window, "report-build", {
        let ui = Rc::clone(ui);
        move || paint_report(&ui)
    });
    on_click(&ui.window, "report-html", {
        let ui = Rc::clone(ui);
        move || export_html(&ui)
    });
    on_click(&ui.window, "report-print", {
        let ui = Rc::clone(ui);
        move || print_invoice(&ui)
    });
    on_click(&ui.window, "category-save", {
        let ui = Rc::clone(ui);
        move || save_category(&ui)
    });
    on_click(&ui.window, "rule-save", {
        let ui = Rc::clone(ui);
        move || save_rule(&ui)
    });
    let timeline = Rc::clone(ui);
    ui.timeline_search
        .connect_changed(move |_| paint_timeline(&timeline));
    let timeline = Rc::clone(ui);
    ui.timeline_afk
        .connect_toggled(move |_| paint_timeline(&timeline));
    let timeline = Rc::clone(ui);
    ui.timeline_category
        .connect_selected_notify(move |_| paint_timeline(&timeline));
    let ranged = Rc::clone(ui);
    ui.range
        .connect_selected_notify(move |_| request_refresh(&ranged));
    let app_ui = Rc::clone(ui);
    ui.app_switch.connect_active_notify(move |switch| {
        let exe = current_exe();
        if let Err(err) = paths::set_app_autostart(switch.is_active(), &exe) {
            app_ui.message.set_label(&err.to_string());
        }
    });
    let daemon_ui = Rc::clone(ui);
    ui.daemon_switch.connect_active_notify(move |switch| {
        if let Err(err) = set_daemon_autostart(switch.is_active()) {
            daemon_ui.message.set_label(&err);
        }
    });
}

fn on_click(window: &adw::ApplicationWindow, name: &str, action: impl Fn() + 'static) {
    let Some(button) = find_button(window.upcast_ref(), name) else {
        return;
    };
    button.connect_clicked(move |_| action());
}

fn find_button(widget: &gtk::Widget, name: &str) -> Option<gtk::Button> {
    if widget.widget_name().as_str() == name {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            return Some(button.clone());
        }
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_button(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

fn save_timer_edit(ui: &Ui) {
    let Some(entry) = ui.editing_entry.borrow().clone() else {
        ui.message.set_label("Choose Edit on a timer entry first");
        return;
    };
    let body = serde_json::json!({
        "description": ui.timer_description.text().as_str(),
        "category_id": selected_category(&ui.category_ids, &ui.timer_category),
        "start_ts": entry.start_ts,
        "end_ts": entry.end_ts,
    });
    match client().update_entry(entry.id, &body) {
        Ok(_) => {
            ui.editing_entry.borrow_mut().take();
            request_refresh(ui);
        }
        Err(err) => ui.message.set_label(&err.to_string()),
    }
}

fn save_category(ui: &Ui) {
    let name = ui.category_name.text().trim().to_string();
    if name.is_empty() {
        ui.message.set_label("Category name is required");
        return;
    }
    let score = ui.category_score.text().parse::<i32>().unwrap_or(0);
    if !(-2..=2).contains(&score) {
        ui.message.set_label("Score must be from -2 to 2");
        return;
    }
    let color = {
        let text = ui.category_color.text();
        let trimmed = text.trim();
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
    let id = ui.editing_category.get();
    let result = if id >= 0 {
        client().update_category(id, &body)
    } else {
        client().create_category(&body)
    };
    match result {
        Ok(_) => {
            ui.editing_category.set(-1);
            request_refresh(ui);
        }
        Err(err) => ui.message.set_label(&err.to_string()),
    }
}

fn save_rule(ui: &Ui) {
    let pattern = ui.rule_pattern.text().trim().to_string();
    if pattern.is_empty() {
        ui.message.set_label("Pattern is required");
        return;
    }
    let field = choice(
        &ui.rule_field,
        &["app_name", "bundle_id", "window_title", "domain"],
    );
    let match_type = choice(&ui.rule_match, &["contains", "exact", "regex"]);
    let privacy = ui.rule_kind.selected() == 1;
    let body = if privacy {
        serde_json::json!({
            "kind": "privacy",
            "action": choice(&ui.rule_action, &["ignore", "redact_title"]),
            "match_field": field,
            "match_type": match_type,
            "pattern": pattern,
        })
    } else {
        let Some(category_id) = selected_category(&ui.category_ids, &ui.rule_category) else {
            ui.message.set_label("Choose a category for this rule");
            return;
        };
        serde_json::json!({
            "kind": "categorization",
            "category_id": category_id,
            "priority": ui.rule_priority.text().parse::<i32>().unwrap_or(50),
            "match_field": field,
            "match_type": match_type,
            "pattern": pattern,
        })
    };
    let id = ui.editing_rule.get();
    let result = if id >= 0 {
        client().update_rule(id, &body)
    } else {
        client().create_rule(&body)
    };
    match result {
        Ok(_) => {
            ui.editing_rule.set(-1);
            request_refresh(ui);
        }
        Err(err) => ui.message.set_label(&err.to_string()),
    }
}

fn paint_report(ui: &Ui) {
    let mut entries = ui.spans.borrow().clone();
    entries.extend(ui.manuals.borrow().iter().filter_map(manual_span));
    let source = match ui.source.selected() {
        0 => ReportSource::Manual,
        1 => ReportSource::Automatic,
        _ => ReportSource::Combined,
    };
    let group = match ui.group.selected() {
        1 => GroupBy::Day,
        2 => GroupBy::App,
        _ => GroupBy::Category,
    };
    let rounding = match ui.rounding.selected() {
        1 => RoundingPolicy::Up5m,
        2 => RoundingPolicy::Up6m,
        3 => RoundingPolicy::Up15m,
        4 => RoundingPolicy::Nearest15m,
        _ => RoundingPolicy::Exact,
    };
    let built = report::build_report(&entries, source, group, rounding, ui.productive.is_active());
    let rate = ui.rate.text().parse::<f64>().unwrap_or(0.0);
    let client_name = ui.client_name.text();
    let plain = report::invoice_plain("Time invoice", client_name.as_str(), &built, rate);
    let html = report::invoice_html("Time invoice", client_name.as_str(), &built, rate);
    ui.report_buffer.set_text(&plain);
    *ui.invoice_plain.borrow_mut() = plain;
    *ui.invoice_html.borrow_mut() = html;
}

fn export_html(ui: &Ui) {
    if ui.invoice_html.borrow().is_empty() {
        paint_report(ui);
    }
    let html = ui.invoice_html.borrow().clone();
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Export invoice");
    dialog.set_initial_name(Some("invoice.html"));
    let window = ui.window.clone();
    dialog.save(
        Some(&window),
        None::<&gtk::gio::Cancellable>,
        move |result| {
            if let Ok(file) = result {
                if let Some(path) = file.path() {
                    if let Err(err) = std::fs::write(path, &html) {
                        eprintln!("invoice export failed: {err}");
                    }
                }
            }
        },
    );
}

fn print_invoice(ui: &Ui) {
    if ui.invoice_plain.borrow().is_empty() {
        paint_report(ui);
    }
    let plain = ui.invoice_plain.borrow().clone();
    let operation = gtk::PrintOperation::new();
    operation.set_n_pages(1);
    operation.connect_draw_page(move |_operation, context, _page| {
        let layout = context.create_pango_layout();
        layout.set_text(&plain);
        let width = (context.width() * f64::from(gtk::pango::SCALE)) as i32;
        layout.set_width(width);
        pangocairo::functions::show_layout(&context.cairo_context(), &layout);
    });
    let _ = operation.run(gtk::PrintOperationAction::PrintDialog, Some(&ui.window));
}

fn apply(ui: &Rc<Ui>, snapshot: Snapshot) {
    if snapshot.online {
        ui.dot.set_label("Live");
        ui.dot.remove_css_class("offline");
        ui.dot.add_css_class("online");
    } else {
        ui.dot.set_label("Offline");
        ui.dot.remove_css_class("online");
        ui.dot.add_css_class("offline");
    }
    ui.message
        .set_label(snapshot.error.as_deref().unwrap_or(""));
    ui.active
        .set_label(&format!("Active {}", format_duration(snapshot.active_secs)));
    ui.afk
        .set_label(&format!("AFK {}", format_duration(snapshot.afk_secs)));
    ui.pulse.set_label(&format!("Pulse {:.0}", snapshot.pulse));
    ui.current_app.set_label(&snapshot.current_app);
    ui.capability.set_label(&snapshot.capability);
    *ui.spans.borrow_mut() = snapshot.timeline;
    *ui.manuals.borrow_mut() = snapshot.manuals.clone();
    clear(&ui.category_box);
    for (name, secs) in &snapshot.bars {
        ui.category_box
            .append(&label(&format!("{name}  {}", format_duration(*secs))));
    }
    fill_choices(ui, &snapshot.categories);
    fill_categories(ui, &snapshot.categories);
    fill_rules(ui, &snapshot.rules);
    fill_privacy(ui, &snapshot.privacy);
    fill_timer(ui, snapshot.active_timer.as_ref(), &snapshot.manuals);
    paint_timeline(ui);
    fill_recent(ui);
}

fn fill_recent(ui: &Ui) {
    clear(&ui.recent_box);
    let merged = merge::filter_timeline(&ui.spans.borrow(), false, None, None);
    for entry in merged.iter().rev().take(8) {
        ui.recent_box.append(&label(&format!(
            "{}  {}  {}",
            entry.app_name,
            entry.category_name,
            format_duration(entry.duration_secs)
        )));
    }
}

fn paint_timeline(ui: &Ui) {
    clear(&ui.timeline_rows);
    let category = dropdown_text(&ui.timeline_category).filter(|value| value != "All");
    let search = ui.timeline_search.text();
    let needle = if search.trim().is_empty() {
        None
    } else {
        Some(search.as_str())
    };
    let merged = merge::filter_timeline(
        &ui.spans.borrow(),
        ui.timeline_afk.is_active(),
        category.as_deref(),
        needle,
    );
    for entry in merged.iter().rev() {
        ui.timeline_rows.append(&label(&format!(
            "{}  {}  {}  {}",
            entry.app_name,
            entry.category_name,
            entry.window_title.as_deref().unwrap_or(""),
            format_duration(entry.duration_secs)
        )));
    }
}

fn fill_choices(ui: &Ui, categories: &[Category]) {
    let mut ids = vec![None];
    let mut names = vec!["None".to_string()];
    let mut timeline = vec!["All".to_string()];
    for category in categories {
        ids.push(Some(category.id));
        names.push(category.name.clone());
        timeline.push(category.name.clone());
    }
    *ui.category_ids.borrow_mut() = ids;
    set_dropdown(&ui.timer_category, &names);
    set_dropdown(&ui.rule_category, &names);
    set_dropdown(&ui.timeline_category, &timeline);
}

fn fill_categories(ui: &Rc<Ui>, categories: &[Category]) {
    clear(&ui.category_rows);
    for category in categories {
        let caption = format!(
            "{}  {}  {}",
            category.name,
            category.productivity_score,
            category.color.as_deref().unwrap_or("")
        );
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let text = label(&caption);
        text.set_hexpand(true);
        let edit = gtk::Button::with_label("Edit");
        let delete = gtk::Button::with_label("Delete");
        let ui_edit = Rc::clone(ui);
        let chosen = category.clone();
        edit.connect_clicked(move |_| {
            ui_edit.category_name.set_text(&chosen.name);
            ui_edit
                .category_score
                .set_text(&chosen.productivity_score.to_string());
            ui_edit
                .category_color
                .set_text(chosen.color.as_deref().unwrap_or(""));
            ui_edit.editing_category.set(chosen.id);
        });
        let ui_delete = Rc::clone(ui);
        let id = category.id;
        delete.connect_clicked(move |_| match client().delete_category(id) {
            Ok(()) => request_refresh(&ui_delete),
            Err(err) => ui_delete.message.set_label(&err.to_string()),
        });
        row.append(&text);
        row.append(&edit);
        row.append(&delete);
        ui.category_rows.append(&row);
    }
}

fn fill_rules(ui: &Rc<Ui>, rules: &[api::CategorizationRule]) {
    clear(&ui.rule_rows);
    for rule in rules {
        let caption = format!(
            "{}  {} {}  p{}",
            rule.pattern, rule.match_field, rule.match_type, rule.priority
        );
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let text = label(&caption);
        text.set_hexpand(true);
        let edit = gtk::Button::with_label("Edit");
        let delete = gtk::Button::with_label("Delete");
        let ui_edit = Rc::clone(ui);
        let chosen = rule.clone();
        edit.connect_clicked(move |_| {
            ui_edit.rule_kind.set_selected(0);
            ui_edit.rule_pattern.set_text(&chosen.pattern);
            ui_edit.rule_priority.set_text(&chosen.priority.to_string());
            select_text(&ui_edit.rule_field, &chosen.match_field);
            select_text(&ui_edit.rule_match, &chosen.match_type);
            select_id(
                &ui_edit.category_ids,
                &ui_edit.rule_category,
                chosen.category_id,
            );
            ui_edit.editing_rule.set(chosen.id);
        });
        let ui_delete = Rc::clone(ui);
        let id = rule.id;
        delete.connect_clicked(move |_| match client().delete_rule(id, "categorization") {
            Ok(()) => request_refresh(&ui_delete),
            Err(err) => ui_delete.message.set_label(&err.to_string()),
        });
        row.append(&text);
        row.append(&edit);
        row.append(&delete);
        ui.rule_rows.append(&row);
    }
}

fn fill_privacy(ui: &Rc<Ui>, rules: &[api::PrivacyRule]) {
    clear(&ui.privacy_rows);
    for rule in rules {
        let caption = format!(
            "{}  {} {}  {}",
            rule.pattern, rule.match_field, rule.match_type, rule.action
        );
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let text = label(&caption);
        text.set_hexpand(true);
        let edit = gtk::Button::with_label("Edit");
        let delete = gtk::Button::with_label("Delete");
        let ui_edit = Rc::clone(ui);
        let chosen = rule.clone();
        edit.connect_clicked(move |_| {
            ui_edit.rule_kind.set_selected(1);
            ui_edit.rule_pattern.set_text(&chosen.pattern);
            select_text(&ui_edit.rule_field, &chosen.match_field);
            select_text(&ui_edit.rule_match, &chosen.match_type);
            select_text(&ui_edit.rule_action, &chosen.action);
            ui_edit.editing_rule.set(chosen.id);
        });
        let ui_delete = Rc::clone(ui);
        let id = rule.id;
        delete.connect_clicked(move |_| match client().delete_rule(id, "privacy") {
            Ok(()) => request_refresh(&ui_delete),
            Err(err) => ui_delete.message.set_label(&err.to_string()),
        });
        row.append(&text);
        row.append(&edit);
        row.append(&delete);
        ui.privacy_rows.append(&row);
    }
}

fn fill_timer(ui: &Rc<Ui>, active: Option<&ManualEntry>, entries: &[ManualEntry]) {
    if let Some(active) = active {
        ui.timer_active.set_label(&format!(
            "Running  {}  {}",
            active.description,
            format_duration(active.duration_secs)
        ));
    } else {
        ui.timer_active.set_label("Timer stopped");
    }
    clear(&ui.timer_rows);
    for entry in entries {
        let caption = format!(
            "{}  {}  {}",
            entry.description,
            entry.category_name.as_deref().unwrap_or(""),
            format_duration(entry.duration_secs)
        );
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let text = label(&caption);
        text.set_hexpand(true);
        let edit = gtk::Button::with_label("Edit");
        let delete = gtk::Button::with_label("Delete");
        let ui_edit = Rc::clone(ui);
        let chosen = entry.clone();
        edit.connect_clicked(move |_| {
            ui_edit.timer_description.set_text(&chosen.description);
            if let Some(category_id) = chosen.category_id {
                select_id(&ui_edit.category_ids, &ui_edit.timer_category, category_id);
            }
            *ui_edit.editing_entry.borrow_mut() = Some(chosen.clone());
        });
        let ui_delete = Rc::clone(ui);
        let id = entry.id;
        delete.connect_clicked(move |_| match client().delete_entry(id) {
            Ok(()) => request_refresh(&ui_delete),
            Err(err) => ui_delete.message.set_label(&err.to_string()),
        });
        row.append(&text);
        row.append(&edit);
        row.append(&delete);
        ui.timer_rows.append(&row);
    }
}

fn clear(box_: &gtk::Box) {
    while let Some(child) = box_.first_child() {
        box_.remove(&child);
    }
}

fn set_dropdown(dropdown: &gtk::DropDown, labels: &[String]) {
    let selected = dropdown.selected();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    dropdown.set_model(Some(&gtk::StringList::new(&refs)));
    if (selected as usize) < labels.len() {
        dropdown.set_selected(selected);
    }
}

fn dropdown_text(dropdown: &gtk::DropDown) -> Option<String> {
    let model = dropdown.model()?;
    let list = model.downcast_ref::<gtk::StringList>()?;
    list.string(dropdown.selected())
        .map(|value| value.to_string())
}

fn select_text(dropdown: &gtk::DropDown, wanted: &str) {
    let Some(model) = dropdown.model() else {
        return;
    };
    let Some(list) = model.downcast_ref::<gtk::StringList>() else {
        return;
    };
    for index in 0..list.n_items() {
        if list.string(index).as_deref() == Some(wanted) {
            dropdown.set_selected(index);
            return;
        }
    }
}

fn select_id(ids: &RefCell<Vec<Option<i64>>>, dropdown: &gtk::DropDown, wanted: i64) {
    if let Some(index) = ids.borrow().iter().position(|id| *id == Some(wanted)) {
        dropdown.set_selected(index as u32);
    }
}

fn selected_category(ids: &RefCell<Vec<Option<i64>>>, dropdown: &gtk::DropDown) -> Option<i64> {
    ids.borrow()
        .get(dropdown.selected() as usize)
        .copied()
        .flatten()
}

fn choice<'a>(dropdown: &gtk::DropDown, options: &'a [&str]) -> &'a str {
    options
        .get(dropdown.selected() as usize)
        .copied()
        .unwrap_or(options[0])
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

fn format_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60)
}

fn client() -> api::Client {
    api::Client::new(BASE, paths::read_token())
}

fn request_refresh(ui: &Ui) {
    let (from, to) = bounds(ui.range.selected());
    let tx = ui.tx.clone();
    let supervisor = Arc::clone(&ui.supervisor);
    if supervisor.busy.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        let _guard = Busy(Arc::clone(&supervisor));
        let snapshot = collect(&supervisor, from, to);
        let _ = tx.send(UiEvent::Data(Box::new(snapshot)));
    });
}

fn bounds(which: u32) -> (i64, i64) {
    let (start, now) = report::current_today_bounds();
    match which {
        1 => (now - 7 * 86_400, now),
        2 => (now - 30 * 86_400, now),
        _ => (start, now),
    }
}

fn collect(supervisor: &Supervisor, from: i64, to: i64) -> Snapshot {
    let mut snapshot = empty_snapshot();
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
            snapshot.capability = if status.accessibility_granted {
                "Collector: window titles are available.".to_string()
            } else {
                "Collector: app-level fallback. Window titles need X11, a wlroots compositor, or the GNOME extension.".to_string()
            };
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

fn empty_snapshot() -> Snapshot {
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
        error: None,
    }
}

fn current_exe() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("time-linux"))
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

fn daemon_autostart_enabled() -> bool {
    std::process::Command::new("systemctl")
        .args(["--user", "is-enabled", "time.service"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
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

struct TimeTray {
    tx: std::sync::mpsc::Sender<UiEvent>,
}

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
            item("Show", |tray| {
                let _ = tray.tx.send(UiEvent::Show);
            }),
            item("Start daemon", |tray| {
                let _ = tray.tx.send(UiEvent::StartDaemon);
            }),
            item("Quit", |tray| {
                let _ = tray.tx.send(UiEvent::Quit);
            }),
        ]
    }
}

fn item(label: &str, activate: impl Fn(&mut TimeTray) + 'static) -> ksni::MenuItem<TimeTray> {
    ksni::menu::StandardItem {
        label: label.to_string(),
        activate: Box::new(activate),
        ..Default::default()
    }
    .into()
}

fn spawn_tray(tx: std::sync::mpsc::Sender<UiEvent>) {
    ksni::TrayService::new(TimeTray { tx }).spawn();
}

struct Busy(Arc<Supervisor>);

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.busy.store(false, Ordering::Release);
    }
}
