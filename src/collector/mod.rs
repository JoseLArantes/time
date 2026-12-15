#[cfg(target_os = "macos")]
pub mod macos;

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
    #[cfg(not(target_os = "macos"))]
    {
        Box::new(StubWatcher)
    }
}

#[cfg(not(target_os = "macos"))]
struct StubWatcher;

#[cfg(not(target_os = "macos"))]
impl PlatformWatcher for StubWatcher {
    fn sample(&self) -> Result<ActivitySample, CollectorError> {
        Err(CollectorError::Unavailable(
            "activity collection is only implemented for macOS in Release 1".to_string(),
        ))
    }

    fn check_permissions(&self) -> PermissionStatus {
        PermissionStatus {
            accessibility_granted: false,
        }
    }
}
