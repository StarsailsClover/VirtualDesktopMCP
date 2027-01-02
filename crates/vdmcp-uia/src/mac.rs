// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// GitHub@StarsailsClover
//!
//! macOS UI Automation implementation on top of the Accessibility API
//! (`AXUIElement`).
//!
//! - `scan` walks the AX tree of the application window below the CG window id
//!   (`vd_scan` / `vd_find` callers pass the `hwnd` from `vd_windows`, which on
//!   macOS is the `CGWindowID`).
//! - Roles map onto the same normalised control types as the Windows backend
//!   (`AXButton` → Button, `AXCheckBox` → CheckBox, `AXTextField` / `AXTextArea`
//!   → Edit, `AXStaticText` → Text, ...), so `match_control` and `probe` are
//!   shared with Windows.
//! - `invoke` performs `AXPress` (CheckBox / RadioButton report `toggle`),
//!   `set_value` / `get_value` use the `AXValue` attribute.
//!
//! Every operation needs the **Accessibility** TCC permission for the calling
//! process; without it `Uia::new` fails with an actionable message.

use crate::{ActionOutcome, Control, Error, MatchOutcome, ProbeOutcome, Result, match_control};
use std::ffi::{CString, c_char, c_double, c_int, c_void};
use std::hash::{Hash, Hasher};
use std::time::Duration;

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFArrayRef = *const c_void;
type CFDictionaryRef = *const c_void;
type CFIndex = isize;
type CFTypeID = usize;
type Boolean = u8;
type AXError = i32;

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT64_TYPE: c_int = 4;
const K_AX_VALUE_CGPOINT_TYPE: u32 = 1;
const K_AX_VALUE_CGSIZE_TYPE: u32 = 2;
const K_CG_WINDOW_LIST_OPTION_ALL: u32 = 0;
const K_CG_NULL_WINDOW_ID: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGPoint {
    x: c_double,
    y: c_double,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGSize {
    width: c_double,
    height: c_double,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
    fn CFStringGetTypeID() -> CFTypeID;
    fn CFArrayGetTypeID() -> CFTypeID;
    fn CFNumberGetTypeID() -> CFTypeID;
    fn CFBooleanGetTypeID() -> CFTypeID;
    fn CFStringCreateWithCString(alloc: CFTypeRef, c_str: *const c_char, encoding: u32) -> CFStringRef;
    fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
    fn CFStringGetMaximumSizeForEncoding(length: CFIndex, encoding: u32) -> CFIndex;
    fn CFStringGetCString(the_string: CFStringRef, buffer: *mut c_char, buffer_size: CFIndex, encoding: u32) -> Boolean;
    fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
    fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: *const c_void) -> *const c_void;
    fn CFNumberGetValue(number: CFTypeRef, the_type: c_int, value_ptr: *mut c_void) -> Boolean;
    fn CFBooleanGetValue(boolean: CFTypeRef) -> Boolean;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
    fn CGRectMakeWithDictionaryRepresentation(dict: CFDictionaryRef, rect: *mut CGRect) -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> Boolean;
    fn AXUIElementCreateApplication(pid: c_int) -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(element: CFTypeRef, attribute: CFStringRef, value: *mut CFTypeRef) -> AXError;
    fn AXUIElementSetAttributeValue(element: CFTypeRef, attribute: CFStringRef, value: CFTypeRef) -> AXError;
    fn AXUIElementPerformAction(element: CFTypeRef, action: CFStringRef) -> AXError;
    fn AXUIElementCopyActionNames(element: CFTypeRef, names: *mut CFArrayRef) -> AXError;
    fn AXValueGetValue(value: CFTypeRef, the_type: u32, value_ptr: *mut c_void) -> u8;
}

/// Owned CoreFoundation object (`CFRelease` on drop).
struct Cf(CFTypeRef);

impl Cf {
    fn from_owned(r: CFTypeRef) -> Self {
        Self(r)
    }
    fn retain(r: CFTypeRef) -> Self {
        if r.is_null() { Self(r) } else { Self(unsafe { CFRetain(r) }) }
    }
    fn is_null(&self) -> bool {
        self.0.is_null()
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

struct CfKey(CFStringRef);

impl CfKey {
    fn new(s: &str) -> Option<Self> {
        let c = CString::new(s).ok()?;
        let r = unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), K_CF_STRING_ENCODING_UTF8) };
        if r.is_null() { None } else { Some(Self(r)) }
    }
}

impl Drop for CfKey {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

fn cf_string(s: &str) -> Option<Cf> {
    let key = CfKey::new(s)?;
    // CfKey wraps an owned CFString; take ownership without releasing it.
    let raw = key.0;
    std::mem::forget(key);
    Some(Cf::from_owned(raw))
}

fn cf_to_string(s: CFTypeRef) -> Option<String> {
    if s.is_null() {
        return None;
    }
    unsafe {
        if CFGetTypeID(s) != CFStringGetTypeID() {
            return None;
        }
        let len = CFStringGetLength(s);
        let max = CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8);
        if max < 0 {
            return None;
        }
        let mut buf = vec![0u8; (max as usize) + 1];
        let ok = CFStringGetCString(s, buf.as_mut_ptr() as *mut c_char, buf.len() as CFIndex, K_CF_STRING_ENCODING_UTF8);
        if ok == 0 {
            return None;
        }
        let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..end]).into_owned())
    }
}

impl Cf {
    fn as_string(&self) -> Option<String> {
        cf_to_string(self.0)
    }

    fn as_bool(&self) -> Option<bool> {
        if self.is_null() {
            return None;
        }
        unsafe {
            if CFGetTypeID(self.0) == CFBooleanGetTypeID() {
                return Some(CFBooleanGetValue(self.0) != 0);
            }
        }
        None
    }

    fn as_i64(&self) -> Option<i64> {
        if self.is_null() {
            return None;
        }
        unsafe {
            if CFGetTypeID(self.0) != CFNumberGetTypeID() {
                return None;
            }
            let mut n: i64 = 0;
            if CFNumberGetValue(self.0, K_CF_NUMBER_SINT64_TYPE, &mut n as *mut i64 as *mut c_void) != 0 {
                Some(n)
            } else {
                None
            }
        }
    }

    fn as_array(&self) -> Option<Vec<Cf>> {
        if self.is_null() {
            return None;
        }
        unsafe {
            if CFGetTypeID(self.0) != CFArrayGetTypeID() {
                return None;
            }
            let arr = self.0 as CFArrayRef;
            let count = CFArrayGetCount(arr);
            let mut out = Vec::with_capacity(count.max(0) as usize);
            for i in 0..count {
                let item = CFArrayGetValueAtIndex(arr, i);
                if !item.is_null() {
                    out.push(Cf::retain(item));
                }
            }
            Some(out)
        }
    }

    fn point(&self) -> Option<CGPoint> {
        if self.is_null() {
            return None;
        }
        let mut p = CGPoint::default();
        let ok = unsafe { AXValueGetValue(self.0, K_AX_VALUE_CGPOINT_TYPE, &mut p as *mut CGPoint as *mut c_void) };
        (ok != 0).then_some(p)
    }

    fn size(&self) -> Option<CGSize> {
        if self.is_null() {
            return None;
        }
        let mut s = CGSize::default();
        let ok = unsafe { AXValueGetValue(self.0, K_AX_VALUE_CGSIZE_TYPE, &mut s as *mut CGSize as *mut c_void) };
        (ok != 0).then_some(s)
    }
}

fn ax_copy_attr(el: CFTypeRef, attr: &str) -> Option<Cf> {
    let key = CfKey::new(attr)?;
    let mut val: CFTypeRef = std::ptr::null();
    let err = unsafe { AXUIElementCopyAttributeValue(el, key.0, &mut val) };
    if err == 0 && !val.is_null() {
        Some(Cf::from_owned(val))
    } else {
        None
    }
}

fn ax_string_attr(el: CFTypeRef, attr: &str) -> Option<String> {
    ax_copy_attr(el, attr).and_then(|v| v.as_string())
}

fn ax_actions(el: CFTypeRef) -> Vec<String> {
    let mut names: CFArrayRef = std::ptr::null();
    let err = unsafe { AXUIElementCopyActionNames(el, &mut names) };
    if err != 0 || names.is_null() {
        return Vec::new();
    }
    let arr = Cf::from_owned(names as CFTypeRef);
    arr.as_array()
        .map(|items| items.iter().filter_map(|i| i.as_string()).collect())
        .unwrap_or_default()
}

fn ax_error_text(code: AXError) -> String {
    let hint = match code {
        -25211 => " (AX API disabled: grant Accessibility permission)",
        -25204 => " (cannot complete: the app did not answer the request)",
        -25201 => " (invalid UI element)",
        -25202 => " (invalid UI element observer)",
        -25205 => " (attribute unsupported)",
        -25206 => " (action unsupported)",
        -25212 => " (not implemented)",
        _ => "",
    };
    format!("AXError {code}{hint}")
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Map an AX role to the normalised control type shared with the Windows backend.
fn map_role(role: &str) -> Option<&'static str> {
    Some(match role {
        "AXButton" | "AXDisclosureTriangle" => "Button",
        "AXCheckBox" => "CheckBox",
        "AXRadioButton" => "RadioButton",
        "AXPopUpButton" | "AXComboBox" => "ComboBox",
        "AXTextField" | "AXTextArea" | "AXSearchField" => "Edit",
        "AXStaticText" => "Text",
        "AXLink" => "Hyperlink",
        "AXMenuItem" => "MenuItem",
        "AXTab" => "TabItem",
        _ => return None,
    })
}

/// The UIA-style type id for a normalised control type (mirrors the ids used by
/// the Windows backend so `Control.type_id` stays comparable across platforms).
fn type_id_for(kind: &str) -> i32 {
    match kind {
        "Button" => 50000,
        "CheckBox" => 50002,
        "ComboBox" => 50003,
        "Edit" => 50004,
        "Hyperlink" => 50005,
        "ListItem" => 50007,
        "MenuItem" => 50011,
        "RadioButton" => 50013,
        "TabItem" => 50019,
        "Text" => 50020,
        "TreeItem" => 50024,
        "SplitButton" => 50031,
        _ => 0,
    }
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

/// CGWindowList lookup: the owning pid and on-screen frame of a CGWindowID.
fn window_frame(hwnd: i64) -> Option<(u32, Frame)> {
    unsafe {
        let arr = CGWindowListCopyWindowInfo(K_CG_WINDOW_LIST_OPTION_ALL, K_CG_NULL_WINDOW_ID);
        if arr.is_null() {
            return None;
        }
        let array = Cf::from_owned(arr);
        let items = array.as_array()?;
        let num_key = CfKey::new("kCGWindowNumber")?;
        let pid_key = CfKey::new("kCGWindowOwnerPID")?;
        let bounds_key = CfKey::new("kCGWindowBounds")?;
        for item in &items {
            let dict = item.0 as CFDictionaryRef;
            let num = CFDictionaryGetValue(dict, num_key.0);
            if num.is_null() || Cf::retain(num).as_i64() != Some(hwnd) {
                continue;
            }
            let pid = CFDictionaryGetValue(dict, pid_key.0);
            let pid = Cf::retain(pid).as_i64().unwrap_or(0);
            if pid <= 0 {
                continue;
            }
            let bounds = CFDictionaryGetValue(dict, bounds_key.0) as CFDictionaryRef;
            if bounds.is_null() {
                continue;
            }
            let mut r = CGRect::default();
            if !CGRectMakeWithDictionaryRepresentation(bounds, &mut r) {
                continue;
            }
            let frame = Frame {
                left: r.origin.x,
                top: r.origin.y,
                right: r.origin.x + r.size.width,
                bottom: r.origin.y + r.size.height,
            };
            return Some((pid as u32, frame));
        }
        None
    }
}

/// Owned AX element paired with its normalised control.
struct Node {
    el: Cf,
    control: Control,
}

fn read_control(el: &Cf, frame: Frame) -> Option<Control> {
    let role = ax_string_attr(el.0, "AXRole")?;
    let control_type = map_role(&role)?;
    let subrole = ax_string_attr(el.0, "AXSubrole").unwrap_or_default();
    let pos = ax_copy_attr(el.0, "AXPosition")?.point()?;
    let size = ax_copy_attr(el.0, "AXSize")?.size()?;
    let (rx, ry, rw, rh) = (pos.x, pos.y, size.width, size.height);
    if rw < 4.0 || rh < 4.0 {
        return None;
    }
    let vx1 = rx.max(frame.left);
    let vy1 = ry.max(frame.top);
    let vx2 = (rx + rw).min(frame.right);
    let vy2 = (ry + rh).min(frame.bottom);
    if vx2 - vx1 < 4.0 || vy2 - vy1 < 4.0 {
        return None;
    }
    let title = ax_string_attr(el.0, "AXTitle").unwrap_or_default();
    let description = ax_string_attr(el.0, "AXDescription").unwrap_or_default();
    let automation_id = ax_string_attr(el.0, "AXIdentifier").unwrap_or_default();
    let raw_value = ax_copy_attr(el.0, "AXValue");
    let value_text = raw_value
        .as_ref()
        .and_then(|v| v.as_string().or_else(|| v.as_i64().map(|n| n.to_string())))
        .unwrap_or_default();
    let value_type = control_type == "Edit" || control_type == "ComboBox";

    let mut name = collapse_ws(&title);
    if name.is_empty() {
        name = collapse_ws(&description);
    }
    if name.is_empty() && control_type == "Text" {
        name = collapse_ws(&value_text);
    }
    if name.is_empty() && control_type == "Edit" {
        name = collapse_ws(&ax_string_attr(el.0, "AXPlaceholderValue").unwrap_or_default());
    }
    let name_len = name.chars().count();
    if name_len == 0 && !(value_type && !automation_id.is_empty()) {
        return None;
    }
    if name_len > 120 {
        return None;
    }

    let mut invokable = false;
    let mut toggleable = false;
    let toggle_state;
    if control_type != "Text" {
        let actions = ax_actions(el.0);
        invokable = actions.iter().any(|a| a == "AXPress");
        toggleable = matches!(control_type, "CheckBox" | "RadioButton");
        toggle_state = if toggleable {
            match raw_value.as_ref().and_then(|v| v.as_bool().map(i64::from).or_else(|| v.as_i64())) {
                Some(1) => "on".to_string(),
                Some(0) => "off".to_string(),
                _ => String::new(),
            }
        } else {
            String::new()
        };
    } else {
        toggle_state = String::new();
    }
    let enabled = ax_copy_attr(el.0, "AXEnabled").and_then(|v| v.as_bool()).unwrap_or(true);
    let class_name = if subrole.is_empty() { role.clone() } else { subrole };

    Some(Control {
        name,
        control_type: control_type.to_string(),
        type_id: type_id_for(control_type),
        automation_id,
        class_name,
        native_hwnd: 0,
        x: vx1,
        y: vy1,
        w: vx2 - vx1,
        h: vy2 - vy1,
        raw_x: rx,
        raw_y: ry,
        raw_w: rw,
        raw_h: rh,
        clipped: rx < frame.left || ry < frame.top || rx + rw > frame.right || ry + rh > frame.bottom,
        enabled,
        invokable,
        toggleable,
        selection_item: false,
        legacy_default: false,
        value: if value_type { value_text } else { String::new() },
        toggle_state,
    })
}

fn collect_nodes(el: &Cf, frame: Frame, depth: usize, max_controls: usize, visited: &mut usize, out: &mut Vec<Node>) {
    if out.len() >= max_controls || depth > 48 || *visited >= max_controls.saturating_mul(8).max(64) {
        return;
    }
    *visited += 1;
    if let Some(control) = read_control(el, frame) {
        out.push(Node { el: Cf::retain(el.0), control });
        if out.len() >= max_controls {
            return;
        }
    }
    if let Some(children) = ax_copy_attr(el.0, "AXChildren").and_then(|v| v.as_array()) {
        for child in &children {
            collect_nodes(child, frame, depth + 1, max_controls, visited, out);
            if out.len() >= max_controls {
                break;
            }
        }
    }
}

/// A UI Automation client for the macOS Accessibility API.
pub struct Uia;

impl Uia {
    /// Create a client after checking the Accessibility TCC permission.
    pub fn new() -> Result<Self> {
        if unsafe { AXIsProcessTrusted() } == 0 {
            return Err(Error::Platform(
                "Accessibility permission not granted for the app running vdmcp: enable it in System Settings → Privacy & Security → Accessibility (then restart that app)".into(),
            ));
        }
        Ok(Self)
    }

    fn ax_window(&self, hwnd: i64) -> Result<(u32, Frame, Cf)> {
        let (pid, frame) = window_frame(hwnd)
            .ok_or_else(|| Error::Platform(format!("window 0x{hwnd:x} not found in CGWindowList")))?;
        let app_raw = unsafe { AXUIElementCreateApplication(pid as c_int) };
        if app_raw.is_null() {
            return Err(Error::Platform(format!("AXUIElementCreateApplication({pid}) returned null")));
        }
        let app = Cf::from_owned(app_raw);
        let windows = ax_copy_attr(app.0, "AXWindows")
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                Error::Platform(format!(
                    "application {pid} exposes no AXWindows (the app may be unresponsive, or Accessibility permission is missing)"
                ))
            })?;
        let mut chosen: Option<Cf> = None;
        let mut fallback: Option<Cf> = None;
        for w in windows {
            if fallback.is_none() {
                fallback = Some(Cf::retain(w.0));
            }
            // Prefer a window whose AX position/size agrees with the CG frame.
            let pos = ax_copy_attr(w.0, "AXPosition").and_then(|v| v.point());
            let size = ax_copy_attr(w.0, "AXSize").and_then(|v| v.size());
            if let (Some(p), Some(s)) = (pos, size) {
                let tolerance = 24.0;
                let close = (p.x - frame.left).abs() <= tolerance
                    && (p.y - frame.top).abs() <= tolerance
                    && (s.width - (frame.right - frame.left)).abs() <= tolerance
                    && (s.height - (frame.bottom - frame.top)).abs() <= tolerance;
                if close {
                    chosen = Some(w);
                    break;
                }
            }
        }
        let window = chosen.or(fallback).ok_or_else(|| Error::Platform(format!("application {pid} has no AX windows")))?;
        Ok((pid, frame, window))
    }

    fn scan_nodes(&self, hwnd: i64, max_controls: usize) -> Result<Vec<Node>> {
        let (_pid, frame, window) = self.ax_window(hwnd)?;
        let mut out = Vec::new();
        let mut visited = 0usize;
        // The window itself is usually role AXWindow (not a control), so
        // traversing from it naturally skips it while visiting its children.
        collect_nodes(&window, frame, 0, max_controls, &mut visited, &mut out);
        Ok(out)
    }

    /// Scan all controls below `hwnd`, clipped to its CG window frame.
    pub fn scan(&self, hwnd: i64, max_controls: usize) -> Result<Vec<Control>> {
        Ok(self.scan_nodes(hwnd, max_controls)?.into_iter().map(|n| n.control).collect())
    }

    /// Scan + match a natural-language query (or an identifier).
    pub fn find(&self, hwnd: i64, query: &str, max_controls: usize) -> Result<MatchOutcome> {
        let controls = self.scan(hwnd, max_controls)?;
        Ok(match_control(query, &controls))
    }

    /// Pre-action stability probe: re-scan now, wait `settle_ms`, scan again.
    pub fn probe(&self, hwnd: i64, control: &Control, settle_ms: u64) -> Result<ProbeOutcome> {
        let (ox, oy) = control.center();
        let Some(c1) = self.nearest(hwnd, control, ox, oy, 160.0)? else {
            return Ok(ProbeOutcome {
                stable: false,
                moved_px: None,
                reason: "target_not_found_after_rescan".into(),
                rect_now: None,
                center_now: None,
            });
        };
        std::thread::sleep(Duration::from_millis(settle_ms));
        let (x1, y1) = c1.center();
        let Some(c2) = self.nearest(hwnd, &c1, x1, y1, 90.0)? else {
            return Ok(ProbeOutcome {
                stable: false,
                moved_px: None,
                reason: "target_moved_away".into(),
                rect_now: None,
                center_now: None,
            });
        };
        let (x2, y2) = c2.center();
        let moved = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
        Ok(ProbeOutcome {
            stable: moved <= 4.0,
            moved_px: Some(moved),
            reason: if moved <= 4.0 { "stable".into() } else { "moved".into() },
            rect_now: Some([c2.x, c2.y, c2.w, c2.h]),
            center_now: Some([x2, y2]),
        })
    }

    /// Perform the control's native action: `AXPress` on the resolved element.
    pub fn invoke(&self, hwnd: i64, control: &Control) -> Result<ActionOutcome> {
        if control.control_type == "Text" {
            return Err(Error::InvalidInput("Text controls cannot be invoked".into()));
        }
        let el = self.resolve(hwnd, control)?;
        if ax_actions(el.0).iter().any(|a| a == "AXPress") {
            let act = CfKey::new("AXPress").ok_or_else(|| Error::Platform("AXPress key".into()))?;
            let code = unsafe { AXUIElementPerformAction(el.0, act.0) };
            if code == 0 {
                let method = if matches!(control.control_type.as_str(), "CheckBox" | "RadioButton") { "toggle" } else { "invoke" };
                return Ok(ActionOutcome { ok: true, method: method.into(), detail: "AXPress".into() });
            }
            return Err(Error::Platform(format!("AXPress failed: {}", ax_error_text(code))));
        }
        Err(Error::Platform(format!(
            "control {:?} ({}) exposes no AXPress action",
            control.name, control.control_type
        )))
    }

    /// Set text through the `AXValue` attribute.
    pub fn set_value(&self, hwnd: i64, control: &Control, text: &str) -> Result<ActionOutcome> {
        let el = self.resolve(hwnd, control)?;
        let key = CfKey::new("AXValue").ok_or_else(|| Error::Platform("AXValue key".into()))?;
        let value = cf_string(text).ok_or_else(|| Error::Platform("AXValue string".into()))?;
        let code = unsafe { AXUIElementSetAttributeValue(el.0, key.0, value.0) };
        if code != 0 {
            return Err(Error::Platform(format!("AXValue set failed: {}", ax_error_text(code))));
        }
        Ok(ActionOutcome { ok: true, method: "value.set_value".into(), detail: String::new() })
    }

    /// Read text through the `AXValue` attribute.
    pub fn get_value(&self, hwnd: i64, control: &Control) -> Result<String> {
        let el = self.resolve(hwnd, control)?;
        let v = ax_copy_attr(el.0, "AXValue").ok_or_else(|| Error::Platform("control exposes no AXValue".into()))?;
        v.as_string()
            .or_else(|| v.as_i64().map(|n| n.to_string()))
            .ok_or_else(|| Error::Platform("AXValue is not text or a number".into()))
    }

    /// Hash of the scanned control signatures; compare before/after an action.
    pub fn signature(&self, hwnd: i64) -> Result<String> {
        let controls = self.scan(hwnd, 2000)?;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        controls.len().hash(&mut hasher);
        for c in &controls {
            c.signature().hash(&mut hasher);
        }
        Ok(format!("n={};{:016x}", controls.len(), hasher.finish()))
    }

    fn nearest(&self, hwnd: i64, reference: &Control, x: f64, y: f64, max_dist: f64) -> Result<Option<Control>> {
        let controls = self.scan(hwnd, 1500)?;
        let mut best: Option<(f64, Control)> = None;
        for c in controls {
            if c.control_type != reference.control_type {
                continue;
            }
            let same_name = !reference.name.is_empty() && c.name == reference.name;
            let same_id = !reference.automation_id.is_empty() && c.automation_id == reference.automation_id;
            if !same_name && !same_id {
                continue;
            }
            let (cx, cy) = c.center();
            let d = ((cx - x).powi(2) + (cy - y).powi(2)).sqrt();
            if d <= max_dist && best.as_ref().map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, c));
            }
        }
        Ok(best.map(|b| b.1))
    }

    /// Find the live AX element for a previously scanned control.
    fn resolve(&self, hwnd: i64, control: &Control) -> Result<Cf> {
        let nodes = self.scan_nodes(hwnd, 2000)?;
        let (tx, ty) = control.center();
        let mut best: Option<(f64, Cf)> = None;
        for n in nodes {
            let c = &n.control;
            if c.control_type != control.control_type {
                continue;
            }
            let same_name = !control.name.is_empty() && c.name == control.name;
            let same_id = !control.automation_id.is_empty() && c.automation_id == control.automation_id;
            if !same_name && !same_id {
                continue;
            }
            let (cx, cy) = c.center();
            let d = ((cx - tx).powi(2) + (cy - ty).powi(2)).sqrt();
            if best.as_ref().map(|b| d < b.0).unwrap_or(true) {
                if let Some((_, old)) = best.take() {
                    drop(old);
                }
                best = Some((d, n.el));
            }
        }
        best.map(|b| b.1).ok_or_else(|| {
            Error::Platform(format!(
                "control not found in AX tree: {} {:?} (identifier {:?})",
                control.control_type, control.name, control.automation_id
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ax_roles_map_to_shared_control_types() {
        assert_eq!(map_role("AXButton"), Some("Button"));
        assert_eq!(map_role("AXCheckBox"), Some("CheckBox"));
        assert_eq!(map_role("AXRadioButton"), Some("RadioButton"));
        assert_eq!(map_role("AXPopUpButton"), Some("ComboBox"));
        assert_eq!(map_role("AXTextField"), Some("Edit"));
        assert_eq!(map_role("AXTextArea"), Some("Edit"));
        assert_eq!(map_role("AXStaticText"), Some("Text"));
        assert_eq!(map_role("AXWindow"), None);
        assert_eq!(map_role("AXGroup"), None);
    }

    #[test]
    fn type_ids_match_windows_ids() {
        assert_eq!(type_id_for("Button"), 50000);
        assert_eq!(type_id_for("CheckBox"), 50002);
        assert_eq!(type_id_for("Edit"), 50004);
        assert_eq!(type_id_for("Text"), 50020);
        for (name, id) in [
            ("Button", 50000),
            ("CheckBox", 50002),
            ("ComboBox", 50003),
            ("Edit", 50004),
            ("Hyperlink", 50005),
            ("RadioButton", 50013),
            ("TabItem", 50019),
            ("Text", 50020),
            ("MenuItem", 50011),
        ] {
            assert_eq!(crate::control_type_name(id), Some(name), "{name}");
        }
    }

    #[test]
    fn uia_new_reports_accessibility_hint_when_untrusted() {
        // Hosted runners / CI shells are normally not trusted: the error must
        // name the permission instead of failing opaquely.
        if unsafe { AXIsProcessTrusted() } == 0 {
            let err = Uia::new().err().expect("untrusted must fail").to_string();
            assert!(err.contains("Accessibility permission"), "{err}");
        }
    }
}
