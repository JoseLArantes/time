use std::ffi::{c_char, c_void, CStr};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::Utc;
use tracing::warn;

use crate::collector::{ActivitySample, PermissionStatus, PlatformWatcher};
use crate::error::CollectorError;

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFArrayRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CFBooleanRef = *const c_void;
type CFNumberRef = *const c_void;
type AXUIElementRef = *const c_void;
type ObjCId = *mut c_void;
type ObjCSel = *const c_void;
type ObjCClass = *const c_void;

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT32_TYPE: i32 = 3;
const K_CF_NUMBER_SINT64_TYPE: i32 = 4;
const K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE: i32 = 1;
const K_CG_ANY_INPUT_EVENT_TYPE: u32 = u32::MAX;
const K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY: u32 = 1 << 0;
const K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;
const K_AX_ERROR_SUCCESS: i32 = 0;

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> ObjCClass;
    fn sel_registerName(name: *const c_char) -> ObjCSel;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

#[link(name = "AppKit", kind = "framework")]
extern "C" {}

#[link(name = "Foundation", kind = "framework")]
extern "C" {}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFStringCreateWithCString(
        alloc: CFTypeRef,
        c_str: *const c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> bool;
    fn CFStringGetLength(the_string: CFStringRef) -> isize;
    fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
    fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: *const c_void) -> *const c_void;
    fn CFArrayGetCount(the_array: CFArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: isize) -> *const c_void;
    fn CFNumberGetValue(number: CFNumberRef, the_type: i32, value_ptr: *mut c_void) -> bool;
    fn CFBooleanGetValue(boolean: CFBooleanRef) -> bool;
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state_id: i32, event_type: u32) -> f64;
    fn CGSessionCopyCurrentDictionary() -> CFDictionaryRef;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
}

struct AutoreleasePool(*mut c_void);

impl AutoreleasePool {
    fn new() -> Self {
        // SAFETY: `objc_autoreleasePoolPush` returns an opaque pool token paired with `objc_autoreleasePoolPop` on Drop.
        let pool = unsafe { objc_autoreleasePoolPush() };
        Self(pool)
    }
}

impl Drop for AutoreleasePool {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was returned by `objc_autoreleasePoolPush` on the current thread and is popped once on Drop.
            unsafe { objc_autoreleasePoolPop(self.0) };
        }
    }
}

struct OwnedCf(CFTypeRef);

impl OwnedCf {
    fn new(ptr: CFTypeRef) -> Option<Self> {
        if ptr.is_null() {
            None
        } else {
            Some(Self(ptr))
        }
    }

    fn as_ptr(&self) -> CFTypeRef {
        self.0
    }
}

impl Drop for OwnedCf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an owned CoreFoundation reference from a Copy/Create function and is released once on Drop.
            unsafe { CFRelease(self.0) };
        }
    }
}

/// macOS implementation of `PlatformWatcher` using `NSWorkspace`, CoreGraphics, and `AXUIElement`.
pub struct MacosWatcher {
    warned_accessibility: AtomicBool,
}

impl MacosWatcher {
    /// Creates a new `MacosWatcher`.
    pub fn new() -> Self {
        Self {
            warned_accessibility: AtomicBool::new(false),
        }
    }
}

impl Default for MacosWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformWatcher for MacosWatcher {
    fn platform_name(&self) -> &'static str {
        "macOS"
    }

    fn permission_hint(&self) -> Option<&'static str> {
        Some("grant in System Settings -> Privacy & Security -> Accessibility")
    }

    fn sample(&self) -> Result<ActivitySample, CollectorError> {
        let timestamp = Utc::now().timestamp();
        let idle_secs = query_idle_seconds();
        let is_screen_locked = query_screen_locked();

        let (bundle_id, app_name, pid) = query_frontmost_app()?;

        let accessibility_granted = is_accessibility_trusted();
        let window_title = if accessibility_granted {
            pid.and_then(query_focused_window_title)
        } else {
            if !self.warned_accessibility.swap(true, Ordering::Relaxed) {
                warn!(
                    "macOS Accessibility permission is not granted; falling back to app-level tracking without window titles"
                );
            }
            None
        };

        Ok(ActivitySample {
            timestamp,
            bundle_id,
            app_name,
            window_title,
            idle_secs,
            is_screen_locked,
        })
    }

    fn check_permissions(&self) -> PermissionStatus {
        PermissionStatus {
            accessibility_granted: is_accessibility_trusted(),
        }
    }
}

fn is_accessibility_trusted() -> bool {
    // SAFETY: `AXIsProcessTrusted` takes no arguments and returns a boolean indicating Accessibility trust.
    unsafe { AXIsProcessTrusted() }
}

fn query_idle_seconds() -> f64 {
    // SAFETY: `CGEventSourceSecondsSinceLastEventType` is a pure C query with constant state/event IDs.
    let secs = unsafe {
        CGEventSourceSecondsSinceLastEventType(
            K_CG_EVENT_SOURCE_STATE_HID_SYSTEM_STATE,
            K_CG_ANY_INPUT_EVENT_TYPE,
        )
    };
    if secs.is_finite() && secs >= 0.0 {
        secs
    } else {
        0.0
    }
}

fn query_screen_locked() -> bool {
    // SAFETY: `CGSessionCopyCurrentDictionary` returns an owned CFDictionaryRef (or null) that we wrap in `OwnedCf` to release.
    let dict = unsafe { OwnedCf::new(CGSessionCopyCurrentDictionary()) };
    let Some(dict) = dict else {
        return false;
    };

    let Some(key) = cf_string_from_str("CGSSessionScreenIsLocked") else {
        return false;
    };

    // SAFETY: `dict` and `key` are valid non-null CoreFoundation objects.
    let val = unsafe { CFDictionaryGetValue(dict.as_ptr(), key.as_ptr()) };
    if val.is_null() {
        return false;
    }

    // SAFETY: `val` is a valid CFTypeRef from `dict`; we verify it is a CFBoolean before calling `CFBooleanGetValue`.
    unsafe { CFGetTypeID(val) == CFBooleanGetTypeID() && CFBooleanGetValue(val) }
}

fn query_frontmost_app() -> Result<(Option<String>, String, Option<i32>), CollectorError> {
    let _pool = AutoreleasePool::new();

    // Prefer CoreGraphics window list so headless daemons without an NSRunLoop still see live app switches.
    if let Some((pid, owner_name)) = query_topmost_window_owner() {
        if let Some((bundle_id, localized_name)) = running_app_metadata(pid) {
            let app_name = localized_name
                .or(owner_name)
                .or_else(|| bundle_id.clone())
                .unwrap_or_else(|| "Unknown".to_string());
            return Ok((bundle_id, app_name, Some(pid)));
        }
        if let Some(name) = owner_name {
            return Ok((None, name, Some(pid)));
        }
    }

    let ws_class = unsafe_objc_class(c"NSWorkspace")
        .ok_or_else(|| CollectorError::PlatformFailure("NSWorkspace class not found".into()))?;

    let shared_ws_sel = unsafe_sel(c"sharedWorkspace");
    let ws = unsafe_msg_send_id_0(ws_class as ObjCId, shared_ws_sel);
    if ws.is_null() {
        return Err(CollectorError::PlatformFailure(
            "NSWorkspace.sharedWorkspace returned null".into(),
        ));
    }

    let front_app_sel = unsafe_sel(c"frontmostApplication");
    let app = unsafe_msg_send_id_0(ws, front_app_sel);
    if app.is_null() {
        return Ok((None, "Unknown".to_string(), None));
    }

    let bundle_sel = unsafe_sel(c"bundleIdentifier");
    let bundle_ns = unsafe_msg_send_id_0(app, bundle_sel);
    let bundle_id = nsstring_to_string(bundle_ns);

    let name_sel = unsafe_sel(c"localizedName");
    let name_ns = unsafe_msg_send_id_0(app, name_sel);
    let app_name = nsstring_to_string(name_ns)
        .or_else(|| bundle_id.clone())
        .unwrap_or_else(|| "Unknown".to_string());

    let pid_sel = unsafe_sel(c"processIdentifier");
    let pid = unsafe_msg_send_i32_0(app, pid_sel);
    let pid = if pid > 0 { Some(pid) } else { None };

    Ok((bundle_id, app_name, pid))
}

fn query_focused_window_title(pid: i32) -> Option<String> {
    // SAFETY: `AXUIElementCreateApplication` returns an owned AXUIElementRef (or null) wrapped in `OwnedCf`.
    let app_elem = unsafe { OwnedCf::new(AXUIElementCreateApplication(pid)) }?;
    let focused_window_attr = cf_string_from_str("AXFocusedWindow")?;

    let mut window_ref: CFTypeRef = ptr::null();
    // SAFETY: `app_elem` and `focused_window_attr` are valid CF objects and `window_ref` is a valid out-pointer.
    let err = unsafe {
        AXUIElementCopyAttributeValue(
            app_elem.as_ptr(),
            focused_window_attr.as_ptr(),
            &mut window_ref,
        )
    };
    if err != K_AX_ERROR_SUCCESS {
        return None;
    }
    let window_elem = OwnedCf::new(window_ref)?;

    let title_attr = cf_string_from_str("AXTitle")?;
    let mut title_ref: CFTypeRef = ptr::null();
    // SAFETY: `window_elem` and `title_attr` are valid CF objects and `title_ref` is a valid out-pointer.
    let err = unsafe {
        AXUIElementCopyAttributeValue(window_elem.as_ptr(), title_attr.as_ptr(), &mut title_ref)
    };
    if err != K_AX_ERROR_SUCCESS {
        return None;
    }
    let title_cf = OwnedCf::new(title_ref)?;

    // SAFETY: `title_cf` is an owned non-null CFTypeRef; verify it is a CFString before converting.
    let is_string = unsafe { CFGetTypeID(title_cf.as_ptr()) == CFStringGetTypeID() };
    if !is_string {
        return None;
    }

    cf_string_to_string(title_cf.as_ptr()).filter(|s| !s.is_empty())
}

fn cf_string_from_str(s: &str) -> Option<OwnedCf> {
    let cstr = std::ffi::CString::new(s).ok()?;
    // SAFETY: `cstr` is a valid NUL-terminated UTF-8 C string; the returned CFStringRef is owned and wrapped in `OwnedCf`.
    let cf =
        unsafe { CFStringCreateWithCString(ptr::null(), cstr.as_ptr(), K_CF_STRING_ENCODING_UTF8) };
    OwnedCf::new(cf)
}

fn cf_string_to_string(cf_str: CFStringRef) -> Option<String> {
    if cf_str.is_null() {
        return None;
    }
    // SAFETY: `cf_str` is verified to be a non-null CFStringRef by callers.
    let len = unsafe { CFStringGetLength(cf_str) };
    if len <= 0 {
        return Some(String::new());
    }
    // SAFETY: `CFStringGetMaximumSizeForEncoding` computes the worst-case UTF-8 byte length for `len` UTF-16 code units.
    let max_size = unsafe { CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8) } + 1;
    if max_size <= 0 {
        return None;
    }
    let mut buf = vec![0u8; max_size as usize];
    // SAFETY: `buf` has `max_size` bytes allocated and is valid for writing a NUL-terminated UTF-8 string.
    let ok = unsafe {
        CFStringGetCString(
            cf_str,
            buf.as_mut_ptr() as *mut c_char,
            max_size,
            K_CF_STRING_ENCODING_UTF8,
        )
    };
    if !ok {
        return None;
    }
    // SAFETY: `CFStringGetCString` wrote a NUL-terminated C string into `buf` when returning `true`.
    let cstr = unsafe { CStr::from_ptr(buf.as_ptr() as *const c_char) };
    Some(cstr.to_string_lossy().into_owned())
}

fn nsstring_to_string(ns_str: ObjCId) -> Option<String> {
    if ns_str.is_null() {
        return None;
    }
    let utf8_sel = unsafe_sel(c"UTF8String");
    let c_ptr = unsafe_msg_send_cstr_0(ns_str, utf8_sel);
    if c_ptr.is_null() {
        return None;
    }
    // SAFETY: `-[NSString UTF8String]` returns a valid NUL-terminated UTF-8 pointer scoped to the active autorelease pool.
    let cstr = unsafe { CStr::from_ptr(c_ptr) };
    Some(cstr.to_string_lossy().into_owned())
}

fn unsafe_objc_class(name: &CStr) -> Option<ObjCClass> {
    // SAFETY: `name` is a valid NUL-terminated C string.
    let cls = unsafe { objc_getClass(name.as_ptr()) };
    if cls.is_null() {
        None
    } else {
        Some(cls)
    }
}

fn unsafe_sel(name: &CStr) -> ObjCSel {
    // SAFETY: `name` is a valid NUL-terminated C string.
    unsafe { sel_registerName(name.as_ptr()) }
}

fn unsafe_msg_send_id_0(receiver: ObjCId, sel: ObjCSel) -> ObjCId {
    // SAFETY: `objc_msgSend` is transmuted to the exact C ABI signature `(ObjCId, ObjCSel) -> ObjCId` for zero-arg Objective-C methods.
    let func: unsafe extern "C" fn(ObjCId, ObjCSel) -> ObjCId =
        unsafe { std::mem::transmute(objc_msgSend as *const c_void) };
    // SAFETY: Caller ensures `receiver` is a valid ObjC object/class and `sel` returns an object pointer.
    unsafe { func(receiver, sel) }
}

fn unsafe_msg_send_i32_0(receiver: ObjCId, sel: ObjCSel) -> i32 {
    // SAFETY: `objc_msgSend` is transmuted to `(ObjCId, ObjCSel) -> i32` for `processIdentifier` (`pid_t`).
    let func: unsafe extern "C" fn(ObjCId, ObjCSel) -> i32 =
        unsafe { std::mem::transmute(objc_msgSend as *const c_void) };
    // SAFETY: Caller ensures `receiver` is an `NSRunningApplication` and `sel` is `processIdentifier`.
    unsafe { func(receiver, sel) }
}

fn unsafe_msg_send_cstr_0(receiver: ObjCId, sel: ObjCSel) -> *const c_char {
    // SAFETY: `objc_msgSend` is transmuted to `(ObjCId, ObjCSel) -> *const c_char` for `UTF8String`.
    let func: unsafe extern "C" fn(ObjCId, ObjCSel) -> *const c_char =
        unsafe { std::mem::transmute(objc_msgSend as *const c_void) };
    // SAFETY: Caller ensures `receiver` is an `NSString` and `sel` is `UTF8String`.
    unsafe { func(receiver, sel) }
}

fn unsafe_msg_send_id_i32(receiver: ObjCId, sel: ObjCSel, arg: i32) -> ObjCId {
    // SAFETY: `objc_msgSend` is transmuted to `(ObjCId, ObjCSel, i32) -> ObjCId` for `runningApplicationWithProcessIdentifier:`.
    let func: unsafe extern "C" fn(ObjCId, ObjCSel, i32) -> ObjCId =
        unsafe { std::mem::transmute(objc_msgSend as *const c_void) };
    // SAFETY: Caller ensures `receiver` is `NSRunningApplication` class and `arg` is a valid `pid_t`.
    unsafe { func(receiver, sel, arg) }
}

fn running_app_metadata(pid: i32) -> Option<(Option<String>, Option<String>)> {
    let cls = unsafe_objc_class(c"NSRunningApplication")?;
    let sel = unsafe_sel(c"runningApplicationWithProcessIdentifier:");
    let app = unsafe_msg_send_id_i32(cls as ObjCId, sel, pid);
    if app.is_null() {
        return None;
    }

    let bundle_ns = unsafe_msg_send_id_0(app, unsafe_sel(c"bundleIdentifier"));
    let bundle_id = nsstring_to_string(bundle_ns);

    let name_ns = unsafe_msg_send_id_0(app, unsafe_sel(c"localizedName"));
    let localized_name = nsstring_to_string(name_ns);

    Some((bundle_id, localized_name))
}

fn query_topmost_window_owner() -> Option<(i32, Option<String>)> {
    let opts = K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS;
    // SAFETY: `CGWindowListCopyWindowInfo` returns an owned CFArrayRef (or null) wrapped in `OwnedCf`.
    let list = unsafe { OwnedCf::new(CGWindowListCopyWindowInfo(opts, 0)) }?;

    let layer_key = cf_string_from_str("kCGWindowLayer")?;
    let pid_key = cf_string_from_str("kCGWindowOwnerPID")?;
    let name_key = cf_string_from_str("kCGWindowOwnerName")?;

    // SAFETY: `list` is a valid CFArrayRef.
    let count = unsafe { CFArrayGetCount(list.as_ptr()) };
    for idx in 0..count {
        // SAFETY: `idx` is within `0..count` for `list`.
        let entry = unsafe { CFArrayGetValueAtIndex(list.as_ptr(), idx) };
        if entry.is_null() {
            continue;
        }
        // SAFETY: Verify `entry` is a CFDictionaryRef before calling `CFDictionaryGetValue`.
        let is_dict = unsafe { CFGetTypeID(entry) == CFDictionaryGetTypeID() };
        if !is_dict {
            continue;
        }

        let layer = dict_get_i64(entry, layer_key.as_ptr()).unwrap_or(-1);
        if layer != 0 {
            continue;
        }

        let Some(pid) = dict_get_i32(entry, pid_key.as_ptr()) else {
            continue;
        };
        if pid <= 0 {
            continue;
        }

        let owner_name = dict_get_string(entry, name_key.as_ptr());
        if matches!(
            owner_name.as_deref(),
            Some("Window Server") | Some("Dock") | Some("Control Center")
        ) {
            continue;
        }

        return Some((pid, owner_name));
    }

    None
}

fn dict_get_i32(dict: CFDictionaryRef, key: CFTypeRef) -> Option<i32> {
    // SAFETY: `dict` and `key` are valid non-null CF objects.
    let val = unsafe { CFDictionaryGetValue(dict, key) };
    if val.is_null() {
        return None;
    }
    // SAFETY: Verify `val` is a CFNumber before calling `CFNumberGetValue`.
    let is_num = unsafe { CFGetTypeID(val) == CFNumberGetTypeID() };
    if !is_num {
        return None;
    }
    let mut out: i32 = 0;
    // SAFETY: `out` is a valid mutable `i32` pointer matching `K_CF_NUMBER_SINT32_TYPE`.
    let ok = unsafe {
        CFNumberGetValue(
            val,
            K_CF_NUMBER_SINT32_TYPE,
            (&mut out as *mut i32).cast::<c_void>(),
        )
    };
    ok.then_some(out)
}

fn dict_get_i64(dict: CFDictionaryRef, key: CFTypeRef) -> Option<i64> {
    // SAFETY: `dict` and `key` are valid non-null CF objects.
    let val = unsafe { CFDictionaryGetValue(dict, key) };
    if val.is_null() {
        return None;
    }
    // SAFETY: Verify `val` is a CFNumber before calling `CFNumberGetValue`.
    let is_num = unsafe { CFGetTypeID(val) == CFNumberGetTypeID() };
    if !is_num {
        return None;
    }
    let mut out: i64 = 0;
    // SAFETY: `out` is a valid mutable `i64` pointer matching `K_CF_NUMBER_SINT64_TYPE`.
    let ok = unsafe {
        CFNumberGetValue(
            val,
            K_CF_NUMBER_SINT64_TYPE,
            (&mut out as *mut i64).cast::<c_void>(),
        )
    };
    ok.then_some(out)
}

fn dict_get_string(dict: CFDictionaryRef, key: CFTypeRef) -> Option<String> {
    // SAFETY: `dict` and `key` are valid non-null CF objects.
    let val = unsafe { CFDictionaryGetValue(dict, key) };
    if val.is_null() {
        return None;
    }
    // SAFETY: Verify `val` is a CFString before calling `cf_string_to_string`.
    let is_str = unsafe { CFGetTypeID(val) == CFStringGetTypeID() };
    if !is_str {
        return None;
    }
    cf_string_to_string(val).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_metadata_and_permission_checks_are_safe() {
        let watcher = MacosWatcher::new();
        assert_eq!(watcher.platform_name(), "macOS");
        assert!(watcher.permission_hint().is_some());
        let _ = watcher.check_permissions();
        let _default = MacosWatcher::default();
        let _ = is_accessibility_trusted();
        let idle = query_idle_seconds();
        assert!(idle.is_finite() && idle >= 0.0);
        let _ = query_screen_locked();
    }

    #[test]
    fn core_foundation_string_helpers_handle_roundtrip_and_null() {
        let cf = cf_string_from_str("hello world").expect("cf string");
        assert_eq!(
            cf_string_to_string(cf.as_ptr()).as_deref(),
            Some("hello world")
        );

        let empty = cf_string_from_str("").expect("empty cf string");
        assert_eq!(cf_string_to_string(empty.as_ptr()), Some(String::new()));

        assert!(cf_string_from_str("bad\0string").is_none());
        assert_eq!(cf_string_to_string(std::ptr::null()), None);
        assert!(OwnedCf::new(std::ptr::null()).is_none());

        let pool = AutoreleasePool::new();
        drop(pool);
    }

    #[test]
    fn objc_lookup_helpers_handle_missing_and_present_names() {
        assert!(unsafe_objc_class(c"DefinitelyMissingClassXYZ").is_none());
        assert!(unsafe_objc_class(c"NSWorkspace").is_some());
        let sel = unsafe_sel(c"sharedWorkspace");
        assert!(!sel.is_null());
        assert_eq!(nsstring_to_string(std::ptr::null_mut()), None);
    }

    #[test]
    #[ignore = "requires active macOS GUI session"]
    fn sample_and_frontmost_queries_return_structured_data() {
        let watcher = MacosWatcher::new();
        let sample = watcher.sample().expect("sample");
        assert!(sample.timestamp > 0);
        assert!(!sample.app_name.is_empty());
        assert!(sample.idle_secs.is_finite() && sample.idle_secs >= 0.0);

        let (_bundle_id, app_name, _pid) = query_frontmost_app().expect("frontmost app");
        assert!(!app_name.is_empty());
        let _ = query_focused_window_title(std::process::id() as i32);
    }
}
