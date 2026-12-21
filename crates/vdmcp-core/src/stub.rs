// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! Non-Windows stand-in: every desktop operation reports `Unsupported`.

use crate::{CoreError, Frame, MouseButton, Result, WindowInfo};
use std::path::Path;
use std::time::Duration;

pub struct Desktop;

fn unsupported<T>(what: &'static str) -> Result<T> {
    Err(CoreError::Unsupported(what))
}

impl Desktop {
    pub fn create(_name: &str) -> Result<Self> {
        unsupported("CreateDesktop (Windows only)")
    }

    pub fn open(_name: &str) -> Result<Self> {
        unsupported("OpenDesktop (Windows only)")
    }

    pub fn unique_name(prefix: &str) -> String {
        format!("{prefix}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0))
    }

    pub fn name(&self) -> &str {
        ""
    }

    pub fn qualified_name(&self) -> String {
        String::new()
    }

    pub fn verify(&self) -> Result<String> {
        unsupported("verify")
    }

    pub fn launch(&self, _exe: &Path, _args: &[String], _cwd: Option<&Path>) -> Result<u32> {
        unsupported("launch")
    }

    pub fn windows(&self) -> Result<Vec<WindowInfo>> {
        unsupported("windows")
    }

    pub fn visible_windows(&self) -> Result<Vec<WindowInfo>> {
        unsupported("visible_windows")
    }

    pub fn windows_of(&self, _pid: u32) -> Result<Vec<WindowInfo>> {
        unsupported("windows_of")
    }

    pub fn wait_for_window(&self, _pid: u32, _timeout: Duration) -> Result<Option<WindowInfo>> {
        unsupported("wait_for_window")
    }

    pub fn capture(&self, _hwnd: i64) -> Result<Frame> {
        unsupported("capture")
    }

    pub fn move_client(&self, _hwnd: i64, _x: i32, _y: i32) -> Result<()> {
        unsupported("move_client")
    }

    pub fn click_client(&self, _hwnd: i64, _x: i32, _y: i32, _button: MouseButton) -> Result<()> {
        unsupported("click_client")
    }

    pub fn type_text(&self, _hwnd: i64, _text: &str) -> Result<usize> {
        unsupported("type_text")
    }

    pub fn press_key(&self, _hwnd: i64, _key: &str) -> Result<()> {
        unsupported("press_key")
    }

    pub fn release_key(&self, _hwnd: i64, _key: &str) -> Result<()> {
        unsupported("release_key")
    }

    pub fn kill(_pid: u32) -> Result<()> {
        unsupported("kill")
    }
}

/// Desktops in the current window station (diagnostics).
pub fn station_desktops() -> Result<Vec<String>> {
    unsupported("station_desktops")
}

/// Windows of the calling thread's (user's) desktop.
pub fn current_desktop_windows() -> Result<Vec<WindowInfo>> {
    unsupported("current_desktop_windows")
}