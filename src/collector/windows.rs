use crate::collector::{ActivitySample, PermissionStatus, PlatformWatcher};
use crate::error::CollectorError;

/// Windows activity collector scaffold (Win32/UIAutomation backend planned).
pub struct WindowsWatcher;

impl WindowsWatcher {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WindowsWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformWatcher for WindowsWatcher {
    fn platform_name(&self) -> &'static str {
        "Windows"
    }

    fn sample(&self) -> Result<ActivitySample, CollectorError> {
        Err(CollectorError::Unavailable(
            "Windows activity collector (Win32/UIAutomation) is not yet implemented".to_string(),
        ))
    }

    fn check_permissions(&self) -> PermissionStatus {
        PermissionStatus {
            accessibility_granted: false,
        }
    }
}
