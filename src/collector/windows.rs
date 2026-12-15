use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;

use chrono::Utc;
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, PROPERTYKEY};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::RemoteDesktop::{
    WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW,
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowTextW,
    GetWindowThreadProcessId, GA_ROOT,
};

use crate::collector::win_identity::{
    app_display_name, bundle_identity, exe_file_name, idle_seconds, is_frame_host,
    is_lock_screen_process, session_is_locked,
};
use crate::collector::{ActivitySample, PermissionStatus, PlatformWatcher};
use crate::error::CollectorError;

const CORE_WINDOW_CLASS: &str = "Windows.UI.Core.CoreWindow";
const FRAME_WINDOW_CLASS: &str = "ApplicationFrameWindow";

/// `{9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5` — `System.AppUserModel.ID`.
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: windows::core::GUID::from_u128(0x9f4c_2855_9f79_4b39_a8d0_e1d4_2de1_d5f3),
    pid: 5,
};

/// Windows foreground-window collector.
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

    fn permission_hint(&self) -> Option<&'static str> {
        Some("Windows reads the foreground window from an interactive desktop session")
    }

    fn sample(&self) -> Result<ActivitySample, CollectorError> {
        let timestamp = Utc::now().timestamp();
        let idle_secs = query_idle_seconds();
        let hwnd = foreground_root();

        if hwnd.is_invalid() {
            let is_screen_locked = query_session_locked().unwrap_or(false);
            if is_screen_locked {
                return Ok(ActivitySample {
                    timestamp,
                    bundle_id: None,
                    app_name: "Lock screen".to_string(),
                    window_title: None,
                    idle_secs,
                    is_screen_locked: true,
                });
            }
            return Err(CollectorError::Unavailable(
                "no foreground window".to_string(),
            ));
        }

        let class_name = window_class(hwnd);
        let mut target = hwnd;
        let mut image = window_pid(hwnd).and_then(process_image);

        let hosted = image
            .as_ref()
            .is_some_and(|info| is_frame_host(&info.exe_file))
            || class_name.eq_ignore_ascii_case(FRAME_WINDOW_CLASS);
        if hosted {
            if let Some(child) = find_core_window(hwnd) {
                if let Some(child_pid) = window_pid(child) {
                    if let Some(child_image) = process_image(child_pid) {
                        target = child;
                        image = Some(child_image);
                    }
                }
            }
        }

        let window_title = window_title(target);
        let aumid = app_user_model_id(target);
        let (exe_file, product_name) = match &image {
            Some(info) => (info.exe_file.clone(), info.product_name.clone()),
            None => ("Unknown".to_string(), None),
        };
        let lock_from_session = query_session_locked();
        let is_screen_locked =
            lock_from_session.unwrap_or_else(|| is_lock_screen_process(&exe_file));

        Ok(ActivitySample {
            timestamp,
            bundle_id: bundle_identity(aumid.as_deref(), &exe_file),
            app_name: app_display_name(product_name.as_deref(), &exe_file),
            window_title,
            idle_secs,
            is_screen_locked,
        })
    }

    fn check_permissions(&self) -> PermissionStatus {
        PermissionStatus {
            accessibility_granted: interactive_desktop_visible(),
        }
    }
}

struct ProcessImage {
    exe_file: String,
    product_name: Option<String>,
}

struct OwnedProcess(HANDLE);

impl Drop for OwnedProcess {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` was returned by `OpenProcess` and is closed once on drop.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct CoreSearch {
    found: HWND,
}

fn foreground_root() -> HWND {
    // SAFETY: `GetForegroundWindow` and `GetAncestor` read session window state and do not retain pointers.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return hwnd;
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        if root.is_invalid() {
            hwnd
        } else {
            root
        }
    }
}

fn interactive_desktop_visible() -> bool {
    // SAFETY: `GetForegroundWindow` has no pointer arguments and returns a session-local handle.
    !unsafe { GetForegroundWindow() }.is_invalid()
}

fn query_idle_seconds() -> f64 {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a valid `LASTINPUTINFO` whose `cbSize` matches the struct. `GetTickCount` has no pointers.
    unsafe {
        if GetLastInputInfo(&mut info).as_bool() {
            idle_seconds(info.dwTime, GetTickCount())
        } else {
            0.0
        }
    }
}

fn query_session_locked() -> Option<bool> {
    let mut buffer = PWSTR(std::ptr::null_mut());
    let mut bytes = 0u32;
    // SAFETY: `buffer` is an out-pointer initialized by `WTSQuerySessionInformationW` and released with `WTSFreeMemory`.
    let queried = unsafe {
        WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        )
    };
    if queried.is_err() || buffer.0.is_null() {
        if !buffer.0.is_null() {
            // SAFETY: `buffer` was allocated by `WTSQuerySessionInformationW` when non-null.
            unsafe { WTSFreeMemory(buffer.0.cast()) };
        }
        return None;
    }

    let locked = if bytes as usize >= std::mem::size_of::<WTSINFOEXW>() {
        // SAFETY: a successful query of at least `WTSINFOEXW` bytes is the documented layout for `WTSSessionInfoEx`.
        let info = unsafe { &*buffer.0.cast::<WTSINFOEXW>() };
        if info.Level == 1 {
            // SAFETY: `Level == 1` selects the `WTSInfoExLevel1` union arm.
            let flags = unsafe { info.Data.WTSInfoExLevel1.SessionFlags };
            session_is_locked(flags)
        } else {
            None
        }
    } else {
        None
    };
    // SAFETY: `buffer` was allocated by `WTSQuerySessionInformationW` and has not been freed yet.
    unsafe { WTSFreeMemory(buffer.0.cast()) };
    locked
}

fn window_pid(hwnd: HWND) -> Option<u32> {
    let mut pid = 0u32;
    // SAFETY: `pid` is a writable `u32` and `hwnd` is a live window handle from this sample.
    let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if tid == 0 || pid == 0 {
        None
    } else {
        Some(pid)
    }
}

fn window_title(hwnd: HWND) -> Option<String> {
    let mut buf = [0u16; 512];
    // SAFETY: `buf` is writable and its length is passed to `GetWindowTextW`.
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    nonempty_utf16(&buf, n)
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: `buf` is writable and its length is passed to `GetClassNameW`.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    nonempty_utf16(&buf, n).unwrap_or_default()
}

fn find_core_window(parent: HWND) -> Option<HWND> {
    let mut search = CoreSearch {
        found: HWND::default(),
    };
    // SAFETY: `search` stays alive until `EnumChildWindows` returns. The callback only runs during that call.
    unsafe {
        let _ = EnumChildWindows(
            Some(parent),
            Some(enum_core_window),
            LPARAM(&mut search as *mut CoreSearch as isize),
        );
    }
    if search.found.is_invalid() {
        None
    } else {
        Some(search.found)
    }
}

unsafe extern "system" fn enum_core_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the `CoreSearch` pointer passed by `find_core_window`, valid for this enumeration.
    let search = unsafe { &mut *(lparam.0 as *mut CoreSearch) };
    let mut buf = [0u16; 256];
    // SAFETY: `buf` is a local writable buffer sized for `GetClassNameW`.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    if nonempty_utf16(&buf, n).is_some_and(|name| name == CORE_WINDOW_CLASS) {
        search.found = hwnd;
        return BOOL(0);
    }
    BOOL(1)
}

fn process_image(pid: u32) -> Option<ProcessImage> {
    // SAFETY: `OpenProcess` either returns a handle this function owns or an error. No title text is logged.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let owned = OwnedProcess(handle);
    let path = process_image_path(owned.0)?;
    let exe_file = exe_file_name(&path);
    let product_name = product_name(&path);
    Some(ProcessImage {
        exe_file,
        product_name,
    })
}

fn process_image_path(handle: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 32_768];
    let mut len = buf.len() as u32;
    // SAFETY: `buf` is writable, `len` is its capacity in UTF-16 code units, and `handle` is an open process handle.
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
    }
    let n = len as usize;
    nonempty_utf16(&buf, n as i32)
}

fn product_name(path: &str) -> Option<String> {
    let wide = wide_null(path);
    let file = PCWSTR(wide.as_ptr());
    // SAFETY: `file` points at `wide`, which is null-terminated and lives for this function.
    let size = unsafe { GetFileVersionInfoSizeW(file, None) };
    if size == 0 {
        return None;
    }
    let mut block = vec![0u8; size as usize];
    // SAFETY: `block` has `size` bytes and `file` is the same path queried above.
    if unsafe { GetFileVersionInfoW(file, None, size, block.as_mut_ptr().cast()) }.is_err() {
        return None;
    }
    let mut trans_ptr = std::ptr::null_mut();
    let mut trans_len = 0u32;
    let translation = wide_null(r"\VarFileInfo\Translation");
    // SAFETY: `block` is a version-info blob and `translation` is a null-terminated query path.
    let found = unsafe {
        VerQueryValueW(
            block.as_ptr().cast(),
            PCWSTR(translation.as_ptr()),
            &mut trans_ptr,
            &mut trans_len,
        )
        .as_bool()
    };
    if !found || trans_ptr.is_null() || trans_len < 4 {
        return None;
    }
    // SAFETY: `VerQueryValueW` wrote `trans_len` bytes at `trans_ptr`. The first translation is two `u16`s.
    let (lang, codepage) = unsafe { (*trans_ptr.cast::<u16>(), *trans_ptr.cast::<u16>().add(1)) };
    let query = format!("\\StringFileInfo\\{lang:04X}{codepage:04X}\\ProductName");
    let query_wide = wide_null(&query);
    let mut value_ptr = std::ptr::null_mut();
    let mut value_len = 0u32;
    // SAFETY: `query_wide` is null-terminated and `block` is still the version-info blob.
    let found = unsafe {
        VerQueryValueW(
            block.as_ptr().cast(),
            PCWSTR(query_wide.as_ptr()),
            &mut value_ptr,
            &mut value_len,
        )
        .as_bool()
    };
    if !found || value_ptr.is_null() || value_len == 0 {
        return None;
    }
    // SAFETY: `value_ptr` points at `value_len` UTF-16 code units inside `block`.
    let chars = unsafe { std::slice::from_raw_parts(value_ptr.cast::<u16>(), value_len as usize) };
    let text = utf16_chars(chars);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn app_user_model_id(hwnd: HWND) -> Option<String> {
    // SAFETY: `SHGetPropertyStoreForWindow` returns an `IPropertyStore` for `hwnd` or an error.
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(hwnd) }.ok()?;
    // SAFETY: `PKEY_APP_USER_MODEL_ID` is the documented property key. The returned `PROPVARIANT` is cleared below.
    let mut value = unsafe { store.GetValue(&PKEY_APP_USER_MODEL_ID) }.ok()?;
    let text = propvariant_string(&value);
    // SAFETY: `value` was returned by `GetValue` and is cleared once.
    unsafe {
        let _ = PropVariantClear(&mut value);
    }
    text
}

fn propvariant_string(
    value: &windows::Win32::System::Com::StructuredStorage::PROPVARIANT,
) -> Option<String> {
    // SAFETY: reading the `PROPVARIANT` union is valid for the value returned by `IPropertyStore::GetValue`.
    unsafe {
        let inner = &*value.Anonymous.Anonymous;
        if inner.vt != VT_LPWSTR {
            return None;
        }
        let pw = inner.Anonymous.pwszVal;
        if pw.0.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *pw.0.add(len) != 0 {
            len += 1;
            if len > 2048 {
                break;
            }
        }
        let chars = std::slice::from_raw_parts(pw.0, len);
        let text = utf16_chars(chars);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

fn nonempty_utf16(buf: &[u16], len: i32) -> Option<String> {
    if len <= 0 {
        return None;
    }
    let n = (len as usize).min(buf.len());
    let text = utf16_chars(&buf[..n]);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn utf16_chars(chars: &[u16]) -> String {
    let end = chars
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(chars.len());
    OsString::from_wide(&chars[..end])
        .to_string_lossy()
        .into_owned()
}

fn wide_null(value: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    wide.push(0);
    wide
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_does_not_panic() {
        let watcher = WindowsWatcher::new();
        let _ = watcher.sample();
        let _ = watcher.check_permissions();
    }
}
