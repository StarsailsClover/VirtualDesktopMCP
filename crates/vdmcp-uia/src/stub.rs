// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//! Non-Windows stand-in: every UIA operation reports `Unsupported`.

use crate::{ActionOutcome, Control, Error, MatchOutcome, ProbeOutcome, Result};

pub struct Uia;

fn unsupported<T>(what: &'static str) -> Result<T> {
    Err(Error::Unsupported(what))
}

impl Uia {
    pub fn new() -> Result<Self> {
        unsupported("IUIAutomation (Windows only)")
    }

    pub fn scan(&self, _hwnd: i64, _max_controls: usize) -> Result<Vec<Control>> {
        unsupported("scan")
    }

    pub fn find(&self, _hwnd: i64, _query: &str, _max_controls: usize) -> Result<MatchOutcome> {
        unsupported("find")
    }

    pub fn probe(&self, _hwnd: i64, _control: &Control, _settle_ms: u64) -> Result<ProbeOutcome> {
        unsupported("probe")
    }

    pub fn invoke(&self, _hwnd: i64, _control: &Control) -> Result<ActionOutcome> {
        unsupported("invoke")
    }

    pub fn set_value(&self, _hwnd: i64, _control: &Control, _text: &str) -> Result<ActionOutcome> {
        unsupported("set_value")
    }

    pub fn get_value(&self, _hwnd: i64, _control: &Control) -> Result<String> {
        unsupported("get_value")
    }

    pub fn signature(&self, _hwnd: i64) -> Result<String> {
        unsupported("signature")
    }
}