// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! Windows implementation: a Rust-native `IUIAutomation` client (no PowerShell).

use crate::{
    ActionOutcome, Control, Error, MatchOutcome, ProbeOutcome, Result, map_control_type,
    match_control,
};
use std::ffi::c_void;
use std::hash::{Hash, Hasher};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationLegacyIAccessiblePattern, IUIAutomationSelectionItemPattern,
    IUIAutomationTogglePattern, IUIAutomationValuePattern, TreeScope_Descendants,
    UIA_InvokePatternId, UIA_LegacyIAccessiblePatternId, UIA_SelectionItemPatternId,
    UIA_TogglePatternId, UIA_ValuePatternId,
};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, PostMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
};
use windows::core::PWSTR;

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A UIA client bound to the calling thread.
///
/// `IUIAutomation` is apartment-threaded; create and use one `Uia` on the same
/// thread. The COM apartment is initialised as MTA on `new` and uninitialised
/// on drop (only when this object performed the initialisation).
pub struct Uia {
    automation: IUIAutomation,
    uninit_com: bool,
}

impl Uia {
    pub fn new() -> Result<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let uninit_com = hr.0 == 0; // S_OK: this call added a reference
        let automation: IUIAutomation = unsafe {
            CoCreateInstance(&CUIAutomation8, None::<&windows::core::IUnknown>, CLSCTX_INPROC_SERVER)
        }
        .map_err(|e| Error::Platform(format!("CoCreateInstance(CUIAutomation8): {e}")))?;
        Ok(Self { automation, uninit_com })
    }

    /// Scan all controls below `hwnd` (descendants), clipped to its client area.
    pub fn scan(&self, hwnd: i64, max_controls: usize) -> Result<Vec<Control>> {
        let hwnd = HWND(hwnd as *mut c_void);
        let client = client_screen_rect(hwnd)?;
        let root = unsafe { self.automation.ElementFromHandle(hwnd) }
            .map_err(|e| Error::Platform(format!("ElementFromHandle: {e}")))?;
        let cond = unsafe { self.automation.CreateTrueCondition() }
            .map_err(|e| Error::Platform(format!("CreateTrueCondition: {e}")))?;
        let arr = unsafe { root.FindAll(TreeScope_Descendants, &cond) }
            .map_err(|e| Error::Platform(format!("FindAll: {e}")))?;
        let len = unsafe { arr.Length() }.map_err(|e| Error::Platform(format!("Length: {e}")))?;
        let mut out = Vec::new();
        for i in 0..len {
            if out.len() >= max_controls {
                break;
            }
            let Ok(el) = (unsafe { arr.GetElement(i) }) else { continue };
            if let Some(c) = read_control(&el, client) {
                out.push(c);
            }
        }
        Ok(out)
    }

    /// Scan + match a natural-language query (or an automation id).
    pub fn find(&self, hwnd: i64, query: &str, max_controls: usize) -> Result<MatchOutcome> {
        let controls = self.scan(hwnd, max_controls)?;
        Ok(match_control(query, &controls))
    }

    /// Pre-action stability probe: re-scan now, wait `settle_ms`, scan again.
    /// Stable when the centre moves ≤ 4 px between the two scans and the
    /// control stays near where the caller saw it (≤ 160 px, then ≤ 90 px).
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

    /// Perform the control's native semantic action, in priority order:
    /// InvokePattern → TogglePattern → SelectionItemPattern →
    /// LegacyIAccessible DoDefaultAction → PostMessage click fallback.
    pub fn invoke(&self, hwnd: i64, control: &Control) -> Result<ActionOutcome> {
        let h = HWND(hwnd as *mut c_void);
        let el = self.resolve(h, control)?;
        if control.control_type != "Text" {
            if let Ok(p) = unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) } {
                if unsafe { p.Invoke() }.is_ok() {
                    return Ok(ActionOutcome { ok: true, method: "invoke".into(), detail: String::new() });
                }
            }
            if let Ok(p) = unsafe { el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) } {
                if unsafe { p.Toggle() }.is_ok() {
                    return Ok(ActionOutcome { ok: true, method: "toggle".into(), detail: String::new() });
                }
            }
            if let Ok(p) = unsafe { el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) } {
                if unsafe { p.Select() }.is_ok() {
                    return Ok(ActionOutcome { ok: true, method: "select".into(), detail: String::new() });
                }
            }
            if let Ok(p) = unsafe { el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId) } {
                let has_default = unsafe { p.CurrentDefaultAction() }
                    .map(|b| !b.to_string().trim().is_empty())
                    .unwrap_or(false);
                if has_default && unsafe { p.DoDefaultAction() }.is_ok() {
                    return Ok(ActionOutcome { ok: true, method: "legacy_default".into(), detail: String::new() });
                }
            }
        }
        // Fallback: PostMessage click on the control's own window (or the
        // top-level window) at the control centre in client coordinates.
        let target = if control.native_hwnd != 0 {
            HWND(control.native_hwnd as *mut c_void)
        } else {
            h
        };
        let mut pt = POINT {
            x: (control.x + control.w / 2.0).round() as i32,
            y: (control.y + control.h / 2.0).round() as i32,
        };
        unsafe {
            let _ = ScreenToClient(target, &mut pt);
        }
        let pos = (((pt.y as u32 & 0xFFFF) as isize) << 16) | ((pt.x as u32 & 0xFFFF) as isize);
        unsafe {
            PostMessageW(Some(target), WM_MOUSEMOVE, WPARAM(0), LPARAM(pos))
                .map_err(|e| Error::Platform(format!("PostMessageW(move): {e}")))?;
            PostMessageW(Some(target), WM_LBUTTONDOWN, WPARAM(1), LPARAM(pos))
                .map_err(|e| Error::Platform(format!("PostMessageW(down): {e}")))?;
            PostMessageW(Some(target), WM_LBUTTONUP, WPARAM(0), LPARAM(pos))
                .map_err(|e| Error::Platform(format!("PostMessageW(up): {e}")))?;
        }
        Ok(ActionOutcome {
            ok: true,
            method: "post_click".into(),
            detail: format!("client ({},{})", pt.x, pt.y),
        })
    }

    /// Set text through `ValuePattern.SetValue`.
    pub fn set_value(&self, hwnd: i64, control: &Control, text: &str) -> Result<ActionOutcome> {
        let h = HWND(hwnd as *mut c_void);
        let el = self.resolve(h, control)?;
        let p = unsafe { el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
            .map_err(|e| Error::Platform(format!("ValuePattern unavailable: {e}")))?;
        let val = windows::core::BSTR::from(text);
        unsafe { p.SetValue(&val) }.map_err(|e| Error::Platform(format!("SetValue: {e}")))?;
        Ok(ActionOutcome { ok: true, method: "value.set_value".into(), detail: String::new() })
    }

    /// Read text through `ValuePattern.CurrentValue`.
    pub fn get_value(&self, hwnd: i64, control: &Control) -> Result<String> {
        let h = HWND(hwnd as *mut c_void);
        let el = self.resolve(h, control)?;
        let p = unsafe { el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
            .map_err(|e| Error::Platform(format!("ValuePattern unavailable: {e}")))?;
        let b = unsafe { p.CurrentValue() }.map_err(|e| Error::Platform(format!("CurrentValue: {e}")))?;
        Ok(b.to_string())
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

    fn nearest(
        &self,
        hwnd: i64,
        reference: &Control,
        x: f64,
        y: f64,
        max_dist: f64,
    ) -> Result<Option<Control>> {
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

    /// Find the live UIA element for a previously scanned control.
    fn resolve(&self, hwnd: HWND, control: &Control) -> Result<IUIAutomationElement> {
        unsafe {
            let root = self.automation.ElementFromHandle(hwnd)
                .map_err(|e| Error::Platform(format!("ElementFromHandle: {e}")))?;
            let cond = self.automation.CreateTrueCondition()
                .map_err(|e| Error::Platform(format!("CreateTrueCondition: {e}")))?;
            let arr = root.FindAll(TreeScope_Descendants, &cond)
                .map_err(|e| Error::Platform(format!("FindAll: {e}")))?;
            let len = arr.Length().unwrap_or(0);
            let (tx, ty) = control.center();
            let mut best: Option<(f64, IUIAutomationElement)> = None;
            for i in 0..len {
                let Ok(el) = arr.GetElement(i) else { continue };
                let Ok(ct) = el.CurrentControlType() else { continue };
                if ct.0 != control.type_id {
                    continue;
                }
                let n = el.CurrentName().map(|b| collapse_ws(&b.to_string())).unwrap_or_default();
                let aid = el.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
                let same_name = n == control.name;
                let same_id = !control.automation_id.is_empty() && aid == control.automation_id;
                if !same_name && !same_id {
                    continue;
                }
                let Ok(rr) = el.CurrentBoundingRectangle() else { continue };
                let cx = (rr.left + rr.right) as f64 / 2.0;
                let cy = (rr.top + rr.bottom) as f64 / 2.0;
                let d = ((cx - tx).powi(2) + (cy - ty).powi(2)).sqrt();
                if best.as_ref().map(|b| d < b.0).unwrap_or(true) {
                    best = Some((d, el));
                }
            }
            best.map(|b| b.1).ok_or_else(|| {
                Error::Platform(format!(
                    "control not found in UIA tree: {} {:?} (automation_id {:?})",
                    control.control_type, control.name, control.automation_id
                ))
            })
        }
    }
}

impl Drop for Uia {
    fn drop(&mut self) {
        if self.uninit_com {
            unsafe { CoUninitialize() };
        }
    }
}

fn client_screen_rect(hwnd: HWND) -> Result<(f64, f64, f64, f64)> {
    unsafe {
        let mut rc = RECT::default();
        GetClientRect(hwnd, &mut rc).map_err(|e| Error::Platform(format!("GetClientRect: {e}")))?;
        let mut tl = POINT { x: 0, y: 0 };
        let mut br = POINT { x: rc.right, y: rc.bottom };
        let _ = ClientToScreen(hwnd, &mut tl);
        let _ = ClientToScreen(hwnd, &mut br);
        Ok((tl.x as f64, tl.y as f64, br.x as f64, br.y as f64))
    }
}

fn read_control(el: &IUIAutomationElement, client: (f64, f64, f64, f64)) -> Option<Control> {
    unsafe {
        let type_id = el.CurrentControlType().ok()?.0;
        let class_name = el.CurrentClassName().map(|b| b.to_string()).unwrap_or_default();
        let control_type = map_control_type(type_id, &class_name)?;
        if el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false) {
            return None;
        }
        let rr = el.CurrentBoundingRectangle().ok()?;
        let (rx, ry) = (rr.left as f64, rr.top as f64);
        let (rw, rh) = ((rr.right - rr.left) as f64, (rr.bottom - rr.top) as f64);
        if rw < 4.0 || rh < 4.0 {
            return None;
        }
        let (cx1, cy1, cx2, cy2) = client;
        let vx1 = rx.max(cx1);
        let vy1 = ry.max(cy1);
        let vx2 = (rx + rw).min(cx2);
        let vy2 = (ry + rh).min(cy2);
        if vx2 - vx1 < 4.0 || vy2 - vy1 < 4.0 {
            return None;
        }
        let name = collapse_ws(&el.CurrentName().map(|b| b.to_string()).unwrap_or_default());
        let automation_id = el.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
        let name_len = name.chars().count();
        let value_type = control_type == "Edit" || control_type == "ComboBox";
        if name_len == 0 && !(value_type && !automation_id.is_empty()) {
            return None;
        }
        if name_len > 120 {
            return None;
        }
        let mut invokable = false;
        let mut toggleable = false;
        let mut selection_item = false;
        let mut legacy_default = false;
        if control_type != "Text" {
            invokable = el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).is_ok();
            toggleable = el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId).is_ok();
            selection_item = el
                .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                .is_ok();
            legacy_default = el
                .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId)
                .map(|p| {
                    p.CurrentDefaultAction()
                        .map(|b| !b.to_string().trim().is_empty())
                        .unwrap_or(false)
                })
                .unwrap_or(false);
        }
        let toggle_state = if toggleable {
            el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                .ok()
                .and_then(|p| p.CurrentToggleState().ok())
                .map(|s| match s.0 {
                    0 => "off",
                    1 => "on",
                    2 => "indeterminate",
                    _ => "",
                })
                .unwrap_or("")
                .to_string()
        } else {
            String::new()
        };
        let value = if value_type {
            el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|p| p.CurrentValue())
                .map(|b| b.to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        let native_hwnd = el.CurrentNativeWindowHandle().map(|h| h.0 as isize as i64).unwrap_or(0);
        let enabled = el.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(true);
        Some(Control {
            name,
            control_type: control_type.to_string(),
            type_id,
            automation_id,
            class_name,
            native_hwnd,
            x: vx1,
            y: vy1,
            w: vx2 - vx1,
            h: vy2 - vy1,
            raw_x: rx,
            raw_y: ry,
            raw_w: rw,
            raw_h: rh,
            clipped: rx < cx1 || ry < cy1 || rx + rw > cx2 || ry + rh > cy2,
            enabled,
            invokable,
            toggleable,
            selection_item,
            legacy_default,
            value,
            toggle_state,
        })
    }
}

#[allow(dead_code)]
fn _keep(_: PWSTR) {}