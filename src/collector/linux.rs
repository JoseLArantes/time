use crate::collector::{ActivitySample, PermissionStatus, PlatformWatcher};
use crate::error::CollectorError;

/// Linux activity collector scaffold (X11/Wayland backend planned).
pub struct LinuxWatcher;

impl LinuxWatcher {
    pub fn new() -> Self {
        Self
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
        Some("ensure an active X11 or Wayland desktop session is running")
    }

    fn sample(&self) -> Result<ActivitySample, CollectorError> {
        Err(CollectorError::Unavailable(
            "Linux activity collector (X11/Wayland) is not yet implemented".to_string(),
        ))
    }

    fn check_permissions(&self) -> PermissionStatus {
        PermissionStatus {
            accessibility_granted: false,
        }
    }
}
