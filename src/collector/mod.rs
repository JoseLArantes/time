#[cfg(target_os = "linux")]
pub mod linux;
pub mod linux_identity;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod win_identity;
#[cfg(target_os = "windows")]
pub mod windows;

use crate::error::CollectorError;

/// OS-agnostic snapshot of user activity at a single point in time.
#[derive(Debug, Clone, PartialEq)]
pub struct ActivitySample {
    pub timestamp: i64,
    pub bundle_id: Option<String>,
    pub app_name: String,
    pub window_title: Option<String>,
    pub idle_secs: f64,
    pub is_screen_locked: bool,
}

/// Platform permission status reported by the collector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionStatus {
    pub accessibility_granted: bool,
}

/// Abstraction over OS-specific activity collection.
pub trait PlatformWatcher: Send + Sync {
    /// Human-readable OS name for diagnostics (e.g. `"macOS"`, `"Linux"`, `"Windows"`).
    fn platform_name(&self) -> &'static str;

    /// Optional OS-specific remediation hint when window-title permissions are missing.
    fn permission_hint(&self) -> Option<&'static str> {
        None
    }

    /// Captures the current frontmost application, window title (if permitted), idle time, and lock state.
    fn sample(&self) -> Result<ActivitySample, CollectorError>;

    /// Checks whether optional OS permissions (such as macOS Accessibility) are granted.
    fn check_permissions(&self) -> PermissionStatus;
}

/// Returns the default platform watcher for the current OS.
pub fn default_watcher() -> Box<dyn PlatformWatcher> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacosWatcher::new())
    }
    #[cfg(target_os = "linux")]
    {
        Box::new(linux::LinuxWatcher::new())
    }
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsWatcher::new())
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        Box::new(StubWatcher)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
struct StubWatcher;

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
impl PlatformWatcher for StubWatcher {
    fn platform_name(&self) -> &'static str {
        "Unsupported"
    }

    fn sample(&self) -> Result<ActivitySample, CollectorError> {
        Err(CollectorError::Unavailable(
            "activity collection is not implemented for this operating system".to_string(),
        ))
    }

    fn check_permissions(&self) -> PermissionStatus {
        PermissionStatus {
            accessibility_granted: false,
        }
    }
}
