use std::sync::Mutex;

use x11rb::connection::Connection;
use x11rb::properties::WmClass;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, Window};
use x11rb::rust_connection::RustConnection;
use zbus::blocking::{Connection as Bus, Proxy};
use zbus::zvariant::OwnedObjectPath;

use crate::collector::linux_identity::{
    app_display_name, application_dirs, canonical_desktop_id, desktop_entry_name,
    desktop_fallback_name, desktop_file_name, idle_seconds_from_millis,
    idle_seconds_from_screensaver, locked_from_hint, session_kind, SessionKind,
};
use crate::collector::{ActivitySample, PermissionStatus, PlatformWatcher};
use crate::error::CollectorError;

const HINT_GNOME: &str =
    "GNOME is not exposing the focused window. Enable the Time Shell extension.";
const HINT_WAYLAND: &str =
    "This Wayland compositor is not exposing the focused window (wlr-foreign-toplevel).";
const HINT_X11: &str = "Could not read the focused X11 window.";
const HINT_IDLE: &str =
    "Idle time is unavailable. Mutter IdleMonitor and the screensaver service did not answer.";

/// Linux activity collector. X11 and Wayland calls stay inside this type.
pub struct LinuxWatcher {
    state: Mutex<WatcherState>,
}

struct WatcherState {
    x11: Option<X11Conn>,
    session: Option<Bus>,
    system: Option<Bus>,
    last_app_name: String,
    saw_focus: bool,
    idle_known: bool,
    hint: Option<&'static str>,
}

struct X11Conn {
    conn: RustConnection,
    root: Window,
    net_active: u32,
    net_wm_name: u32,
    utf8: u32,
}

enum FocusRead {
    Window {
        desktop_id: String,
        title: Option<String>,
    },
    /// The active window disappeared between queries.
    Stale,
    Missing,
}

impl LinuxWatcher {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(WatcherState {
                x11: None,
                session: None,
                system: None,
                last_app_name: String::new(),
                saw_focus: false,
                idle_known: false,
                hint: None,
            }),
        }
    }
}

impl Default for LinuxWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformWatcher for LinuxWatcher {
    fn platform_name(&self) -> &'static str {
        "Linux"
    }

    fn permission_hint(&self) -> Option<&'static str> {
        self.state
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .hint
    }

    fn sample(&self) -> Result<ActivitySample, CollectorError> {
        let kind = session_kind(
            std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
            std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
            std::env::var("DISPLAY").ok().as_deref(),
        );
        let desktop = desktop_fallback_name(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref());

        let focus = match kind {
            SessionKind::X11 => self.read_x11(),
            SessionKind::Wayland => self
                .read_wayland()
                .or_else(|| self.read_gnome_focus())
                .map(|(id, title)| FocusRead::Window {
                    desktop_id: canonical_desktop_id(&id),
                    title: non_empty(title),
                })
                .unwrap_or(FocusRead::Missing),
            SessionKind::Headless => FocusRead::Missing,
        };

        let (idle_secs, idle_known) = self.read_idle();
        let is_screen_locked = self.read_locked();

        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        let (app_name, bundle_id, window_title, saw_focus) = match focus {
            FocusRead::Window { desktop_id, title } => {
                let display =
                    app_display_name(lookup_desktop_name(&desktop_id).as_deref(), &desktop_id);
                state.last_app_name = display.clone();
                (display, non_empty(desktop_id), title, true)
            }
            FocusRead::Stale => {
                let name = if state.last_app_name.is_empty() {
                    desktop.to_string()
                } else {
                    state.last_app_name.clone()
                };
                (name, None, None, state.saw_focus)
            }
            FocusRead::Missing => (desktop.to_string(), None, None, false),
        };
        state.saw_focus = saw_focus;
        state.idle_known = idle_known;
        state.hint = hint_for(kind, desktop, saw_focus, idle_known);

        Ok(ActivitySample {
            timestamp: chrono::Utc::now().timestamp(),
            bundle_id,
            app_name,
            window_title,
            idle_secs,
            is_screen_locked,
        })
    }

    fn check_permissions(&self) -> PermissionStatus {
        PermissionStatus {
            accessibility_granted: self
                .state
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .saw_focus,
        }
    }
}

fn hint_for(
    kind: SessionKind,
    desktop: &str,
    saw_focus: bool,
    idle_known: bool,
) -> Option<&'static str> {
    if !saw_focus {
        return Some(match kind {
            SessionKind::Wayland if desktop == "GNOME" => HINT_GNOME,
            SessionKind::Wayland => HINT_WAYLAND,
            SessionKind::X11 => HINT_X11,
            SessionKind::Headless => HINT_X11,
        });
    }
    if !idle_known {
        Some(HINT_IDLE)
    } else {
        None
    }
}

fn non_empty(value: String) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

impl LinuxWatcher {
    fn read_x11(&self) -> FocusRead {
        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        if state.x11.is_none() {
            state.x11 = connect_x11();
        }
        let read = {
            let Some(x11) = state.x11.as_ref() else {
                return FocusRead::Missing;
            };
            match active_window(x11) {
                Ok(Some(window)) => window_identity(x11, window),
                Ok(None) => return FocusRead::Missing,
                Err(()) => Err(()),
            }
        };
        match read {
            Ok(Some(focus)) => focus,
            Ok(None) => FocusRead::Stale,
            Err(()) => {
                state.x11 = None;
                FocusRead::Missing
            }
        }
    }

    fn read_wayland(&self) -> Option<(String, String)> {
        focused_wayland_toplevel()
    }

    fn read_gnome_focus(&self) -> Option<(String, String)> {
        self.with_session(gnome_focus)
    }

    fn read_idle(&self) -> (f64, bool) {
        let millis = self.with_session(mutter_idle_millis);
        if let Some(millis) = millis {
            return (idle_seconds_from_millis(millis), true);
        }
        let seconds = self.with_session(screensaver_idle_seconds);
        if let Some(seconds) = seconds {
            return (idle_seconds_from_screensaver(seconds), true);
        }
        (0.0, false)
    }

    fn read_locked(&self) -> bool {
        locked_from_hint(self.with_system(logind_locked))
    }

    /// Runs a session-bus call off the Tokio worker so zbus can `block_on` safely.
    fn with_session<T: Send>(&self, work: impl FnOnce(&Bus) -> Option<T> + Send) -> Option<T> {
        let existing = {
            let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
            state.session.take()
        };
        let joined = std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    let bus = existing.or_else(|| Bus::session().ok());
                    let value = bus.as_ref().and_then(work);
                    (bus, value)
                })
                .join()
        });
        let Ok((bus, value)) = joined else {
            return None;
        };
        self.state
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .session = bus;
        value
    }

    fn with_system<T: Send>(&self, work: impl FnOnce(&Bus) -> Option<T> + Send) -> Option<T> {
        let existing = {
            let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
            state.system.take()
        };
        let joined = std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    let bus = existing.or_else(|| Bus::system().ok());
                    let value = bus.as_ref().and_then(work);
                    (bus, value)
                })
                .join()
        });
        let Ok((bus, value)) = joined else {
            return None;
        };
        self.state
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .system = bus;
        value
    }
}

fn connect_x11() -> Option<X11Conn> {
    let (conn, screen) = RustConnection::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let net_active = conn
        .intern_atom(false, b"_NET_ACTIVE_WINDOW")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let net_wm_name = conn
        .intern_atom(false, b"_NET_WM_NAME")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let utf8 = conn
        .intern_atom(false, b"UTF8_STRING")
        .ok()?
        .reply()
        .ok()?
        .atom;
    Some(X11Conn {
        conn,
        root,
        net_active,
        net_wm_name,
        utf8,
    })
}

fn active_window(x11: &X11Conn) -> Result<Option<Window>, ()> {
    let cookie = x11
        .conn
        .get_property(false, x11.root, x11.net_active, AtomEnum::WINDOW, 0, 1)
        .map_err(|_| ())?;
    let reply = cookie.reply_unchecked().map_err(|_| ())?;
    let Some(reply) = reply else {
        return Ok(None);
    };
    let window = reply.value32().and_then(|mut values| values.next());
    Ok(window.filter(|window| *window != 0))
}

fn window_identity(x11: &X11Conn, window: Window) -> Result<Option<FocusRead>, ()> {
    let class_cookie = WmClass::get(&x11.conn, window).map_err(|_| ())?;
    let class = class_cookie.reply_unchecked().map_err(|_| ())?;
    let Some(class) = class else {
        return Ok(Some(FocusRead::Stale));
    };
    let class_name = String::from_utf8_lossy(class.class());
    let instance = String::from_utf8_lossy(class.instance());
    let raw = if class_name.trim().is_empty() {
        instance
    } else {
        class_name
    };
    let desktop_id = canonical_desktop_id(&raw);
    if desktop_id.is_empty() {
        return Ok(Some(FocusRead::Stale));
    }
    let title = window_title(x11, window);
    Ok(Some(FocusRead::Window { desktop_id, title }))
}

fn window_title(x11: &X11Conn, window: Window) -> Option<String> {
    text_property(&x11.conn, window, x11.net_wm_name, x11.utf8).or_else(|| {
        text_property(
            &x11.conn,
            window,
            AtomEnum::WM_NAME.into(),
            AtomEnum::STRING.into(),
        )
    })
}

fn text_property(
    conn: &RustConnection,
    window: Window,
    property: u32,
    type_: u32,
) -> Option<String> {
    let reply = conn
        .get_property(false, window, property, type_, 0, 1024)
        .ok()?
        .reply_unchecked()
        .ok()??;
    if reply.value.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&reply.value);
    let text = text.trim_end_matches('\0').trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn lookup_desktop_name(desktop_id: &str) -> Option<String> {
    let file_name = desktop_file_name(desktop_id);
    if file_name.is_empty() {
        return None;
    }
    let home = std::env::var("HOME").ok();
    let dirs = application_dirs(
        std::env::var("XDG_DATA_HOME").ok().as_deref(),
        std::env::var("XDG_DATA_DIRS").ok().as_deref(),
        home.as_deref(),
    );
    for dir in dirs {
        let path = std::path::Path::new(&dir).join(&file_name);
        let Ok(contents) = std::fs::read_to_string(path) else {
            continue;
        };
        if let Some(name) = desktop_entry_name(&contents) {
            return Some(name);
        }
    }
    None
}

fn mutter_idle_millis(bus: &Bus) -> Option<u64> {
    let proxy = Proxy::new(
        bus,
        "org.gnome.Mutter.IdleMonitor",
        "/org/gnome/Mutter/IdleMonitor/Core",
        "org.gnome.Mutter.IdleMonitor",
    )
    .ok()?;
    proxy.call("GetIdletime", &()).ok()
}

fn screensaver_idle_seconds(bus: &Bus) -> Option<u32> {
    let proxy = Proxy::new(
        bus,
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
        "org.freedesktop.ScreenSaver",
    )
    .ok()?;
    proxy.call("GetSessionIdleTime", &()).ok()
}

fn logind_locked(bus: &Bus) -> Option<bool> {
    let session_id = std::env::var("XDG_SESSION_ID").ok()?;
    let manager = Proxy::new(
        bus,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .ok()?;
    let path: OwnedObjectPath = manager.call("GetSession", &(session_id,)).ok()?;
    let session = Proxy::new(
        bus,
        "org.freedesktop.login1",
        path.as_str(),
        "org.freedesktop.login1.Session",
    )
    .ok()?;
    session.get_property("LockedHint").ok()
}

fn gnome_focus(bus: &Bus) -> Option<(String, String)> {
    let dbus = Proxy::new(
        bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    )
    .ok()?;
    let owned: bool = dbus
        .call("NameHasOwner", &("com.time.tracker.Shell",))
        .ok()?;
    if !owned {
        return None;
    }
    let shell = Proxy::new(
        bus,
        "com.time.tracker.Shell",
        "/com/time/tracker/Shell",
        "com.time.tracker.Shell",
    )
    .ok()?;
    let (app_id, title): (String, String) = shell.call("GetFocus", &()).ok()?;
    if app_id.trim().is_empty() && title.trim().is_empty() {
        None
    } else {
        Some((app_id, title))
    }
}

fn focused_wayland_toplevel() -> Option<(String, String)> {
    use wayland_client::protocol::wl_registry;
    use wayland_client::{
        globals::{registry_queue_init, GlobalListContents},
        Connection, Dispatch, QueueHandle,
    };
    use wayland_protocols_wlr::foreign_toplevel::v1::client::{
        zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
        zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
    };

    struct Top {
        handle: ZwlrForeignToplevelHandleV1,
        app_id: String,
        title: String,
        activated: bool,
    }

    struct WaylandState {
        tops: Vec<Top>,
    }

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WaylandState {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for WaylandState {
        fn event(
            state: &mut Self,
            _: &ZwlrForeignToplevelManagerV1,
            event: zwlr_foreign_toplevel_manager_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
                state.tops.push(Top {
                    handle: toplevel,
                    app_id: String::new(),
                    title: String::new(),
                    activated: false,
                });
            }
        }
    }

    impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for WaylandState {
        fn event(
            state: &mut Self,
            proxy: &ZwlrForeignToplevelHandleV1,
            event: zwlr_foreign_toplevel_handle_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            let Some(top) = state.tops.iter_mut().find(|top| top.handle == *proxy) else {
                return;
            };
            match event {
                zwlr_foreign_toplevel_handle_v1::Event::Title { title } => top.title = title,
                zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => top.app_id = app_id,
                zwlr_foreign_toplevel_handle_v1::Event::State { state: bytes } => {
                    top.activated = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|chunk| u32::from_ne_bytes(*chunk) == 2);
                }
                zwlr_foreign_toplevel_handle_v1::Event::Closed => {
                    top.activated = false;
                    top.app_id.clear();
                }
                _ => {}
            }
        }
    }

    let conn = Connection::connect_to_env().ok()?;
    let (globals, mut queue) = registry_queue_init::<WaylandState>(&conn).ok()?;
    let queue_handle = queue.handle();
    let _manager = globals
        .bind::<ZwlrForeignToplevelManagerV1, _, _>(&queue_handle, 1..=3, ())
        .ok()?;
    let mut state = WaylandState { tops: Vec::new() };
    queue.roundtrip(&mut state).ok()?;
    queue.roundtrip(&mut state).ok()?;
    let top = state
        .tops
        .iter()
        .find(|top| top.activated)
        .or_else(|| state.tops.first())?;
    if top.app_id.trim().is_empty() && top.title.trim().is_empty() {
        return None;
    }
    Some((top.app_id.clone(), top.title.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an active Linux desktop session"]
    fn sample_reads_a_session_without_panicking() {
        let watcher = LinuxWatcher::new();
        let sample = watcher.sample().expect("sample");
        assert!(!sample.app_name.is_empty());
        assert!(sample.idle_secs.is_finite() && sample.idle_secs >= 0.0);
        let _ = watcher.check_permissions();
        let _ = watcher.permission_hint();
    }
}
