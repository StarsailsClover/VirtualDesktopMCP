// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// GitHub@StarsailsClover
//!
//! `vdmcp-core` — the desktop backend of VirtualDesktopMCP.
//!
//! On Windows a "virtual desktop" here is a **desktop object** created with
//! `CreateDesktopW` inside the current window station (`WinSta0`). Programs
//! launched with `lpDesktop = "WinSta0\<name>"` live on it: their windows are
//! never composited onto the user's screen and the user's mouse and keyboard
//! are untouched.
//!
//! This is an **input and visibility** boundary, not a security boundary: the
//! agent runs as the same user in the same session and shares files, registry
//! and network with the host.
//!
//! Input is posted directly to a window handle (`PostMessageW`), never through
//! `SendInput` (which targets the *active* desktop and would hit the user's
//! screen).
//!
//! On macOS there is no private-desktop object: the same API exists with
//! **shared-desktop** semantics (`mac.rs`) — a named registry of the processes
//! launched on it, driven through `CGWindowList`, `CGEventPostToPid` and
//! `screencapture`. Launched apps appear on the user's desktop and the calling
//! app needs one-time Accessibility / Screen Recording permissions.
//!
//! On every other target the same API exists and returns
//! [`CoreError::Unsupported`].

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(any(windows, target_os = "macos")))]
mod stub;

#[cfg(windows)]
pub use win::{Desktop, current_desktop_windows, station_desktops};
#[cfg(target_os = "macos")]
pub use mac::{Desktop, current_desktop_windows, station_desktops};
#[cfg(not(any(windows, target_os = "macos")))]
pub use stub::{Desktop, current_desktop_windows, station_desktops};

/// Whether `name` is a desktop managed by VirtualDesktopMCP: the literal
/// prefix `vdmcp-` followed by 1–48 characters from `[A-Za-z0-9._-]`.
///
/// This covers both the generated names (`vdmcp-<pid>-<n>` from
/// `Desktop::unique_name`) and user-chosen names passed to `vd_open {name}`
/// / `vd_task_start {desktop}` (e.g. `vdmcp-editor`, `vdmcp-build.2`).
/// `vd_open` and `vd_attach` share this predicate, so a stray tool call can
/// never create or attach to `Default`, `Winlogon` or any other desktop in
/// the window station.
pub const VDMCP_DESKTOP_SUFFIX_MAX: usize = 48;

pub fn is_vdmcp_desktop_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("vdmcp-") else {
        return false;
    };
    !rest.is_empty()
        && rest.len() <= VDMCP_DESKTOP_SUFFIX_MAX
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Window classes Windows creates per GUI thread (or per input session) as
/// input/IME infrastructure. Their windows are 50×50, sit at the bottom-right
/// of the monitor, have no title, belong to the app's own process and are
/// `WS_VISIBLE` — so size, visibility and pid filters let them through. They
/// are never real app windows (found on Windows 11 when a window with an Edit
/// control lives on a private desktop: `IME`, `MSCTFIME UI`, the input
/// indicator overlay and the touch tooltip); `vd_windows` / `vd_status` / the
/// monitor stage skip them by class.
pub fn is_system_helper_window_class(class: &str) -> bool {
    const HELPER_CLASSES: [&str; 5] = [
        "IME",
        "MSCTFIME UI",
        "UAC_InputIndicatorOverlayWnd",
        "UAC Input Indicator",
        "Touch Tooltip Window",
    ];
    HELPER_CLASSES.iter().any(|c| class.eq_ignore_ascii_case(c))
}

/// Whether a window is worth listing to callers / showing on the stage:
/// visible (`WS_VISIBLE`) and at least one pixel in size. `EnumDesktopWindows`
/// also returns the zero-size hidden helper windows every desktop carries
/// (tooltips, IME / TSF text services, hook message windows); those are noise
/// for `vd_windows`, `vd_status` and any UI, and `PrintWindow` fails on them.
pub fn is_visible_window(w: &WindowInfo) -> bool {
    w.visible && w.rect.width() > 0 && w.rect.height() > 0
}

/// Errors returned by the desktop backend.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("unsupported on this platform: {0}")]
    Unsupported(&'static str),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("platform error: {0}")]
    Platform(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;

/// Whether this build has a desktop backend (Windows private desktops; macOS
/// shared-desktop sessions).
pub const fn platform_supported() -> bool {
    cfg!(windows) || cfg!(target_os = "macos")
}

/// Permissions the desktop backend needs from the OS. Windows needs none (both
/// flags are `true`); macOS reports its TCC state (Accessibility for input and
/// UI trees, Screen Recording for capture); other platforms report `false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permissions {
    pub accessibility: bool,
    pub screen_recording: bool,
}

/// Current permission state for this build's backend.
pub fn permissions() -> Permissions {
    #[cfg(windows)]
    {
        Permissions { accessibility: true, screen_recording: true }
    }
    #[cfg(target_os = "macos")]
    {
        mac::permissions()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Permissions { accessibility: false, screen_recording: false }
    }
}

/// A rectangle in pixels (screen coordinates for window rects, client-relative
/// for input).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    pub fn area(&self) -> i64 {
        i64::from(self.width()) * i64::from(self.height())
    }
}

/// A top-level window discovered on a desktop.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    /// Native window handle, carried as an integer.
    pub hwnd: i64,
    /// Owning process id.
    pub pid: u32,
    /// Window title (may be empty).
    pub title: String,
    /// Window rectangle in the desktop's (virtual) screen coordinates.
    pub rect: Rect,
    /// Whether the window is currently shown.
    pub visible: bool,
}

impl WindowInfo {
    /// Human-readable label used in diagnostics and tool output.
    pub fn label(&self) -> String {
        format!(
            "0x{:x} pid={} {:?} {}x{} at ({},{}){}",
            self.hwnd,
            self.pid,
            self.title,
            self.rect.width(),
            self.rect.height(),
            self.rect.left,
            self.rect.top,
            if self.visible { "" } else { " [hidden]" }
        )
    }
}

/// A captured frame, RGBA8, row-major, top-down.
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Frame {
    /// Number of distinct RGB colours present (alpha ignored). 1 means a flat
    /// (likely blank) capture.
    pub fn distinct_colours(&self) -> usize {
        use std::collections::HashSet;
        let mut set = HashSet::new();
        for px in self.rgba.chunks_exact(4) {
            set.insert((u32::from(px[0]) << 16) | (u32::from(px[1]) << 8) | u32::from(px[2]));
        }
        set.len()
    }

    /// Fraction of pixels equal to the given RGB colour.
    pub fn colour_coverage(&self, r: u8, g: u8, b: u8) -> f32 {
        let total = (self.width as usize * self.height as usize).max(1);
        let hits = self
            .rgba
            .chunks_exact(4)
            .filter(|px| px[0] == r && px[1] == g && px[2] == b)
            .count();
        hits as f32 / total as f32
    }

    /// Encode the frame as PNG (RGB8, no alpha channel).
    pub fn to_png(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, self.width, self.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc
            .write_header()
            .map_err(|e| CoreError::Platform(format!("png header: {e}")))?;
        let mut rgb = Vec::with_capacity(self.width as usize * self.height as usize * 3);
        for px in self.rgba.chunks_exact(4) {
            rgb.extend_from_slice(&px[..3]);
        }
        writer
            .write_image_data(&rgb)
            .map_err(|e| CoreError::Platform(format!("png data: {e}")))?;
        drop(writer);
        Ok(out)
    }
}

/// Mouse button for `click_client`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
}

/// Parse a key name into a Windows virtual-key code.
///
/// `None` for unknown multi-character names. Single ASCII letters/digits map
/// to their uppercase virtual-key code.
pub fn parse_vk(name: &str) -> Option<u32> {
    let lower = name.trim().to_ascii_lowercase();
    let vk = match lower.as_str() {
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "escape" | "esc" => 0x1B,
        "backspace" | "back" => 0x08,
        "space" => 0x20,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        _ => {
            let bytes = lower.as_bytes();
            if bytes.len() != 1 {
                return None;
            }
            match bytes[0] {
                b'a'..=b'z' => u32::from(bytes[0].to_ascii_uppercase()),
                b'0'..=b'9' => u32::from(bytes[0]),
                _ => return None,
            }
        }
    };
    Some(vk)
}

/// Pack client x/y into the `lParam` of a mouse message.
pub fn pack_xy(x: i32, y: i32) -> isize {
    let x = (x as u32 & 0xFFFF) as isize;
    let y = (y as u32 & 0xFFFF) as isize;
    (y << 16) | x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_area() {
        let r = Rect { left: 10, top: 20, right: 110, bottom: 70 };
        assert_eq!(r.width(), 100);
        assert_eq!(r.height(), 50);
        assert_eq!(r.area(), 5000);
    }

    #[test]
    fn vk_names() {
        assert_eq!(parse_vk("Enter"), Some(0x0D));
        assert_eq!(parse_vk("esc"), Some(0x1B));
        assert_eq!(parse_vk("a"), Some(0x41));
        assert_eq!(parse_vk("7"), Some(0x37));
        assert_eq!(parse_vk("f13"), None);
        assert_eq!(parse_vk(""), None);
    }

    #[test]
    fn vdmcp_desktop_names() {
        // Generated names.
        assert!(is_vdmcp_desktop_name("vdmcp-12844-0"));
        assert!(is_vdmcp_desktop_name("vdmcp-1-12"));
        // User-chosen names from vd_open {name}.
        assert!(is_vdmcp_desktop_name("vdmcp-editor"));
        assert!(is_vdmcp_desktop_name("vdmcp-build.2"));
        assert!(is_vdmcp_desktop_name("vdmcp-work_1"));
        assert!(is_vdmcp_desktop_name("vdmcp-1"));
        // Reserved system desktops and anything outside the scheme are refused.
        assert!(!is_vdmcp_desktop_name("Default"));
        assert!(!is_vdmcp_desktop_name("Winlogon"));
        assert!(!is_vdmcp_desktop_name("WinSta0\\Default"));
        assert!(!is_vdmcp_desktop_name("custom-12844-0"));
        assert!(!is_vdmcp_desktop_name("VDMCP-editor"), "prefix is case-sensitive");
        assert!(!is_vdmcp_desktop_name("vdmcp-"), "the suffix must not be empty");
        assert!(!is_vdmcp_desktop_name("vdmcp-a/b"));
        assert!(!is_vdmcp_desktop_name("vdmcp-a b"));
        assert!(!is_vdmcp_desktop_name("vdmcp-桌面"));
        let longest = format!("vdmcp-{}", "a".repeat(VDMCP_DESKTOP_SUFFIX_MAX));
        assert!(is_vdmcp_desktop_name(&longest));
        let too_long = format!("vdmcp-{}", "a".repeat(VDMCP_DESKTOP_SUFFIX_MAX + 1));
        assert!(!is_vdmcp_desktop_name(&too_long));
    }

    #[test]
    fn system_helper_classes_are_filtered() {
        for c in [
            "IME",
            "ime",
            "MSCTFIME UI",
            "msctfime ui",
            "UAC_InputIndicatorOverlayWnd",
            "uac_inputindicatoroverlaywnd",
            "UAC Input Indicator",
            "Touch Tooltip Window",
        ] {
            assert!(is_system_helper_window_class(c), "{c}");
        }
        for c in ["VDMCPTarget", "Notepad", "IME Window", "UAC Input Indicator X", ""] {
            assert!(!is_system_helper_window_class(c), "{c}");
        }
    }

    #[test]
    fn visible_window_filter() {
        let mut w = WindowInfo { hwnd: 1, pid: 2, title: "app".into(), rect: Rect { left: 0, top: 0, right: 480, bottom: 320 }, visible: true };
        assert!(is_visible_window(&w));
        w.visible = false;
        assert!(!is_visible_window(&w), "hidden windows (tooltips / IME helpers) are not listed");
        w.visible = true;
        w.rect = Rect::default();
        assert!(!is_visible_window(&w), "zero-size windows are not listed");
    }

    #[test]
    fn pack_xy_packs_low_words() {
        assert_eq!(pack_xy(100, 80), (80 << 16) | 100);
        assert_eq!(pack_xy(0, 0), 0);
    }

    #[test]
    fn png_roundtrip_header() {
        let f = Frame { width: 2, height: 2, rgba: vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 9, 9, 255] };
        assert_eq!(f.distinct_colours(), 4);
        let png = f.to_png().expect("png");
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    }
}