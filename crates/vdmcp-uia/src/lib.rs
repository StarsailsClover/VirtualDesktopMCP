// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// GitHub@StarsailsClover
//!
//! `vdmcp-uia` — UI Automation layer of VirtualDesktopMCP.
//!
//! Pure matching logic (text normalisation, candidate building, scoring,
//! uniqueness thresholds, type mapping) lives here so it can be unit-tested on
//! any platform. The Windows implementation (`win.rs`) wraps a Rust-native
//! `IUIAutomation` client and reuses these rules; the rules are ported from
//! PrimaPoint's `electron/uia.cjs`. The macOS implementation (`mac.rs`) walks
//! the Accessibility (`AXUIElement`) tree of the target app and maps AX roles
//! onto the same control types; it needs the Accessibility TCC permission.
//!
//! Notes for private (non-active) desktops:
//! - Controls are scanned from a window handle (`ElementFromHandle`), never by
//!   screen point (`FromPoint` / `WindowFromPoint`), which uses active-desktop
//!   semantics.
//! - Geometry is clipped to the window's client rectangle; actions fall back to
//!   client-relative `PostMessage` clicks.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(any(windows, target_os = "macos")))]
mod stub;

#[cfg(windows)]
pub use win::Uia;
#[cfg(target_os = "macos")]
pub use mac::Uia;
#[cfg(not(any(windows, target_os = "macos")))]
pub use stub::Uia;

/// Errors returned by the UIA layer.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unsupported on this platform: {0}")]
    Unsupported(&'static str),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("uia error: {0}")]
    Platform(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Whether this build has a UI Automation backend (Windows `IUIAutomation`;
/// macOS Accessibility / `AXUIElement`).
pub const fn platform_supported() -> bool {
    cfg!(windows) || cfg!(target_os = "macos")
}

/// One interactive control discovered in a window's UIA tree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Control {
    pub name: String,
    /// Normalised type name, e.g. `Button`, `Edit`, `CheckBox`, `Text`.
    pub control_type: String,
    /// Raw UIA control type id.
    pub type_id: i32,
    pub automation_id: String,
    pub class_name: String,
    pub native_hwnd: i64,
    /// Visible rectangle clipped to the window client area (screen coordinates).
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Raw (unclipped) bounding rectangle (screen coordinates).
    pub raw_x: f64,
    pub raw_y: f64,
    pub raw_w: f64,
    pub raw_h: f64,
    pub clipped: bool,
    pub enabled: bool,
    pub invokable: bool,
    pub toggleable: bool,
    pub selection_item: bool,
    pub legacy_default: bool,
    /// Value pattern text (Edit / ComboBox only, empty otherwise).
    pub value: String,
    /// Toggle state for controls with TogglePattern: "off" | "on" | "indeterminate".
    #[serde(default)]
    pub toggle_state: String,
}

impl Control {
    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Short identity string used for after-action verification.
    pub fn signature(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}",
            self.control_type, self.name, self.automation_id, self.enabled, self.value, self.toggle_state, self.class_name
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoredControl {
    pub name: String,
    pub control_type: String,
    pub score: i32,
}

/// Result of matching a query against a list of controls.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchOutcome {
    pub found: Option<Control>,
    pub score: i32,
    pub candidates: Vec<String>,
    pub top: Vec<ScoredControl>,
    pub total: usize,
}

/// Result of the pre-action stability probe (two scans `settle_ms` apart).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeOutcome {
    pub stable: bool,
    /// Centre displacement between the two scans (None when a scan lost the target).
    pub moved_px: Option<f64>,
    pub reason: String,
    pub rect_now: Option<[f64; 4]>,
    pub center_now: Option<[f64; 2]>,
}

/// Result of an action (invoke / toggle / select / legacy / set value).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionOutcome {
    pub ok: bool,
    pub method: String,
    pub detail: String,
}

/// Programmatic names for the UIA control type ids we care about.
pub fn control_type_name(id: i32) -> Option<&'static str> {
    Some(match id {
        50000 => "Button",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50007 => "ListItem",
        50008 => "List",
        50011 => "MenuItem",
        50013 => "RadioButton",
        50019 => "TabItem",
        50020 => "Text",
        50024 => "TreeItem",
        50031 => "SplitButton",
        50033 => "Pane",
        _ => return None,
    })
}

/// Whether a control type takes part in matching / verification.
pub fn is_allowed_type(type_name: &str) -> bool {
    matches!(
        type_name,
        "Button"
            | "CheckBox"
            | "ComboBox"
            | "Edit"
            | "Hyperlink"
            | "ListItem"
            | "RadioButton"
            | "SplitButton"
            | "TabItem"
            | "TreeItem"
            | "MenuItem"
            | "Text"
    )
}

/// Map a raw control type id + Win32 class name to the normalised type name.
///
/// Legacy WinForms / Win32 controls are often exposed as `Pane`; the window
/// class restores what they really are (ported from PrimaPoint):
/// BUTTON → Button, EDIT → Edit, LISTBOX → List, COMBOBOX → ComboBox,
/// STATIC → Text. `List` and `Pane` itself are not scanned (as in PrimaPoint).
pub fn map_control_type(type_id: i32, class_name: &str) -> Option<&'static str> {
    let name = control_type_name(type_id)?;
    if name == "Pane" {
        let upper = class_name.to_ascii_uppercase();
        let mapped = if upper.contains("BUTTON") {
            "Button"
        } else if upper.contains("EDIT") {
            "Edit"
        } else if upper.contains("LISTBOX") {
            "List"
        } else if upper.contains("COMBOBOX") {
            "ComboBox"
        } else if upper.contains("STATIC") {
            "Text"
        } else {
            return None;
        };
        return is_allowed_type(mapped).then_some(mapped);
    }
    is_allowed_type(name).then_some(name)
}

/// Lowercase, strip all whitespace, strip common CJK/ASCII punctuation.
pub fn normalize_text(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|c| {
            !c.is_whitespace()
                && !"，。！？、；：,.!?;:'\"“”‘’（）()[]【】「」《》〈〉".contains(*c)
        })
        .collect()
}

static LEADING_POLITE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:请你|麻烦你|你帮我|您帮我|可以帮我|能不能帮我|请|麻烦|帮我|帮忙|可以|能不能|你|您)?").unwrap());
static LEADING_STEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:先|首先|然后|接着|随后|之后|另外|并且|而且|再|并)").unwrap());
static LEADING_VERBS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:点击|点一下|点下|点开|点|按下|按一下|按|长按一下|长按|按住|双击|右键点击|右键单击|右击|右键|勾选一下|取消勾选|取消选择|勾选|勾上|选中|选择|点选|输入|填写|填入|键入|写上|打开|click|tap|press|open|double[\s-]?click|right[\s-]?click|long[\s-]?press)").unwrap()
});
static LOCATION_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^在[^，。]{1,18}?(?:页面|面板|窗口|区域|列表|输入框|搜索框|文本框|栏|框|页)(?:里|中|上|内)?").unwrap()
});
static INDICATORS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:一下那个|一下|那个|这个)+").unwrap());
static SUFFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:按钮|按键|链接|菜单项|选项|标签|输入框|搜索框|文本框|编辑框|下拉框|输入栏|搜索栏|键)$").unwrap()
});

fn push_unique(out: &mut Vec<String>, s: &str) {
    if !s.is_empty() && !out.iter().any(|x| x == s) {
        out.push(s.to_string());
    }
}

/// Build the candidate target strings from a natural-language query.
///
/// e.g. "请帮我点击「提交」按钮" → ["请帮我点击提交按钮", "点击提交按钮", "提交按钮", "提交"]
pub fn build_candidates(task: &str) -> Vec<String> {
    let task_norm = normalize_text(task);
    let mut out = Vec::new();
    push_unique(&mut out, &task_norm);

    // Repeatedly strip polite prefixes / step words.
    let mut base = task_norm.clone();
    for _ in 0..6 {
        let next1 = LEADING_POLITE.replace(&base, "").into_owned();
        let next = LEADING_STEP.replace(&next1, "").into_owned();
        if next == base {
            break;
        }
        base = next;
    }

    // Strip a leading location phrase when present ("在设置页…" / "在输入框里…").
    let without_location = LOCATION_PREFIX.replace(&base, "").into_owned();
    if !without_location.is_empty() && without_location != base {
        base = without_location.clone();
        push_unique(&mut out, &without_location);
    }

    let mut target = LEADING_VERBS.replace(&base, "").into_owned();
    target = INDICATORS.replace(&target, "").into_owned();
    push_unique(&mut out, &target);

    let stripped = SUFFIX.replace(&target, "").into_owned();
    if stripped.chars().count() >= 2 && stripped != target {
        push_unique(&mut out, &stripped);
    }
    out
}

/// Score one normalised name against the candidates (Ported from PrimaPoint).
pub fn score_control(name_norm: &str, candidates: &[String]) -> i32 {
    let mut best = 0;
    let name_len = name_norm.chars().count() as i32;
    for cand in candidates {
        if cand.is_empty() || name_norm.is_empty() {
            continue;
        }
        let cand_len = cand.chars().count() as i32;
        let s = if name_norm == cand {
            100
        } else if name_norm.contains(cand.as_str()) && cand_len >= 2 {
            82 + cand_len.min(10)
        } else if cand.contains(name_norm) && name_len >= 2 {
            68 + name_len.min(12)
        } else {
            0
        };
        best = best.max(s);
    }
    best
}

/// Match a query against scanned controls.
///
/// Decisive hit: top score ≥ 82 and at least 6 points ahead of the runner-up
/// (or no runner-up). Otherwise nothing is chosen and `top` lists candidates.
/// `automation_id` is scored the same way as the name so a control can be
/// addressed by its id.
pub fn match_control(query: &str, controls: &[Control]) -> MatchOutcome {
    let candidates = build_candidates(query);
    let mut scored: Vec<(usize, i32)> = Vec::new();
    for (i, c) in controls.iter().enumerate() {
        let name_norm = normalize_text(&c.name);
        let id_norm = normalize_text(&c.automation_id);
        let mut score = 0;
        if !name_norm.is_empty() {
            score = score.max(score_control(&name_norm, &candidates));
        }
        if !id_norm.is_empty() && id_norm == normalize_text(query) {
            score = score.max(100);
        }
        if score > 0 {
            scored.push((i, score));
        }
    }
    scored.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| controls[a.0].name.chars().count().cmp(&controls[b.0].name.chars().count()))
    });
    let top: Vec<ScoredControl> = scored
        .iter()
        .take(5)
        .map(|(i, s)| ScoredControl {
            name: controls[*i].name.clone(),
            control_type: controls[*i].control_type.clone(),
            score: *s,
        })
        .collect();
    let best = scored.first().copied();
    let second = scored.get(1).copied();
    let (found, score) = match best {
        Some((i, s)) => {
            let decisive = s >= 82 && second.map(|(_, s2)| s >= s2 + 6).unwrap_or(true);
            (decisive.then(|| controls[i].clone()), s)
        }
        None => (None, 0),
    };
    MatchOutcome { found, score, candidates, top, total: controls.len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctl(name: &str, ty: &str, auto_id: &str) -> Control {
        Control {
            name: name.into(),
            control_type: ty.into(),
            type_id: 0,
            automation_id: auto_id.into(),
            class_name: String::new(),
            native_hwnd: 0,
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
            raw_x: 0.0,
            raw_y: 0.0,
            raw_w: 10.0,
            raw_h: 10.0,
            clipped: false,
            enabled: true,
            invokable: true,
            toggleable: false,
            selection_item: false,
            legacy_default: false,
            value: String::new(),
            toggle_state: String::new(),
        }
    }

    #[test]
    fn normalises_text() {
        assert_eq!(normalize_text("  Click Me，现在！  "), "clickme现在");
        assert_eq!(normalize_text("“提交”按钮"), "提交按钮");
    }

    #[test]
    fn builds_candidates_like_primapoint() {
        let c = build_candidates("请帮我点击「提交」按钮");
        assert!(c.contains(&"提交".to_string()), "{c:?}");
        let c = build_candidates("在设置页勾选 开启通知");
        assert!(c.contains(&"开启通知".to_string()), "{c:?}");
        let c = build_candidates("点击 Increment 按钮");
        assert!(c.contains(&"increment".to_string()), "{c:?}");
    }

    #[test]
    fn scoring_matches_primapoint_numbers() {
        let cands = vec!["提交".to_string()];
        assert_eq!(score_control("提交", &cands), 100);
        assert_eq!(score_control("提交订单", &cands), 84);
        assert_eq!(score_control("提", &cands), 0);
        let cands = vec!["enableme".to_string()];
        assert_eq!(score_control("enableme", &cands), 100);
    }

    #[test]
    fn decisive_vs_ambiguous() {
        let controls = vec![ctl("提交", "Button", ""), ctl("提交订单", "Button", "")];
        let m = match_control("点击提交按钮", &controls);
        assert!(m.found.is_some());
        assert_eq!(m.found.unwrap().name, "提交");

        let controls = vec![ctl("OK", "Button", ""), ctl("OK", "Button", ""), ctl("Cancel", "Button", "")];
        let m = match_control("OK", &controls);
        assert!(m.found.is_none(), "two identical OK buttons must be ambiguous");
        assert_eq!(m.top.len(), 2);
    }

    #[test]
    fn matches_by_automation_id() {
        let controls = vec![ctl("", "Edit", "101"), ctl("Increment", "Button", "2")];
        let m = match_control("101", &controls);
        assert_eq!(m.found.unwrap().automation_id, "101");
    }

    #[test]
    fn legacy_pane_mapping() {
        assert_eq!(map_control_type(50033, "WindowsForms10.BUTTON.app.0.1"), Some("Button"));
        assert_eq!(map_control_type(50033, "WindowsForms10.EDIT.app.0.1"), Some("Edit"));
        assert_eq!(map_control_type(50033, "Static"), Some("Text"));
        assert_eq!(map_control_type(50033, "SomeCustomClass"), None);
        assert_eq!(map_control_type(50000, "Button"), Some("Button"));
        assert_eq!(map_control_type(50026, "Group"), None);
    }
}