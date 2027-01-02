// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//!
//! `vdmcp-mcp` — VirtualDesktopMCP MCP server (stdio and Streamable HTTP,
//! JSON-RPC 2.0, protocol revision 2025-06-18 and earlier).
//!
//! The server is the control plane: it runs on the caller's desktop, owns the
//! private desktops created with `vd_open`, and exposes tools to launch apps
//! on them, list their windows, capture them, inspect them through UI
//! Automation and act on their controls (`vd_*`).
//!
//! Every tool returns MCP `content` blocks; tool-level failures are reported
//! as `{isError: true}` with a text message (per the MCP tools specification),
//! while protocol errors use JSON-RPC error objects.

use serde_json::{Value, json};
use std::time::{Duration, Instant};
use vdmcp_core::{Desktop, MouseButton, WindowInfo};

pub mod http;

pub const SERVER_NAME: &str = "vdmcp-mcp";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn b64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).map(|b| u32::from(*b)).unwrap_or(0);
        let b2 = chunk.get(2).map(|b| u32::from(*b)).unwrap_or(0);
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn arg_str(args: &Value, key: &str) -> std::result::Result<String, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("missing or invalid string argument `{key}`"))
}

fn arg_str_opt(args: &Value, key: &str) -> std::result::Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("argument `{key}` must be a string")),
    }
}

fn arg_i64(args: &Value, key: &str) -> std::result::Result<i64, String> {
    match args.get(key) {
        Some(Value::Number(n)) => n.as_i64().ok_or_else(|| format!("argument `{key}` must be an integer")),
        Some(Value::String(s)) => {
            let s = s.trim();
            let parsed = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                i64::from_str_radix(hex, 16)
            } else {
                s.parse::<i64>()
            };
            parsed.map_err(|_| format!("argument `{key}` must be an integer or 0x-hex string"))
        }
        _ => Err(format!("missing integer argument `{key}`")),
    }
}

fn arg_u64_opt(args: &Value, key: &str, default: u64) -> std::result::Result<u64, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Number(n)) => n.as_u64().ok_or_else(|| format!("argument `{key}` must be a non-negative integer")),
        Some(_) => Err(format!("argument `{key}` must be a non-negative integer")),
    }
}

fn arg_bool_opt(args: &Value, key: &str, default: bool) -> std::result::Result<bool, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("argument `{key}` must be a boolean")),
    }
}

fn arg_str_array_opt(args: &Value, key: &str) -> std::result::Result<Option<Vec<String>>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| v.as_str().map(|s| s.to_string()).ok_or_else(|| format!("argument `{key}` must be an array of strings")))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map(Some),
        Some(_) => Err(format!("argument `{key}` must be an array of strings")),
    }
}

fn text_content(text: impl Into<String>) -> Value {
    json!({ "type": "text", "text": text.into() })
}

fn json_text(value: &Value) -> Value {
    text_content(serde_json::to_string(value).unwrap_or_else(|_| "null".into()))
}

// ---------------------------------------------------------------------------
// Tool schemas
// ---------------------------------------------------------------------------

pub(crate) const TOOL_NAMES: &[&str] = &[
    "vd_status",
    "vd_open",
    "vd_list",
    "vd_attach",
    "vd_windows",
    "vd_launch",
    "vd_screenshot",
    "vd_scan",
    "vd_find",
    "vd_act",
    "vd_input",
    "vd_close",
    "vd_close_desktop",
];

pub fn tool_defs() -> Value {
    let hwnd_schema = json!({ "type": "integer", "description": "Window handle (hwnd, integer or 0x-hex string) returned by vd_launch / vd_windows." });
    json!([
        {
            "name": "vd_status",
            "description": "Server status: version, platform support flags, managed virtual desktops and window count.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "vd_open",
            "description": "Create a virtual desktop and return its name for use in other tools. On Windows this is a private desktop object in WinSta0 (programs never appear on the user's screen and the user's mouse/keyboard are untouched). On macOS this is a shared-desktop session: programs launched on it appear on the current user desktop and are driven through Accessibility / CGEvent / screen capture, which need one-time TCC permissions (Accessibility + Screen Recording).",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string", "description": "Optional desktop name: must match vdmcp-<name> where <name> is 1–48 ASCII letters, digits, '-', '_' or '.' (e.g. vdmcp-editor); shared with vd_attach. Default: unique vdmcp-<pid>-<n>." } },
                "additionalProperties": false
            }
        },
        {
            "name": "vd_list",
            "description": "List the virtual desktops managed by this server session.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "vd_attach",
            "description": "Attach to an existing vdmcp desktop created by another process or session in the same window station (for example the task desktop of vdmcp-harness, or a named desktop created with vd_open {name}), then use the usual vd_windows / vd_screenshot / vd_scan / vd_find / vd_act / vd_input tools on it. Only names starting with `vdmcp-` followed by 1–48 ASCII letters, digits, '-', '_' or '.' are accepted; Default, Winlogon and arbitrary desktops are refused. An attached desktop is not owned by this session: vd_close_desktop only detaches from it.",
            "inputSchema": {
                "type": "object",
                "properties": { "desktop": { "type": "string", "description": "Existing vdmcp-<name> desktop (the `desktop` field returned by vd_open / vd_task_start / vd_task_status / vd_list)." } },
                "required": ["desktop"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_windows",
            "description": "List visible top-level windows on a managed virtual desktop (hidden zero-size helper windows such as tooltips and IME/TSF message windows are filtered out).",
            "inputSchema": {
                "type": "object",
                "properties": { "desktop": { "type": "string" } },
                "required": ["desktop"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_launch",
            "description": "Launch an executable on a managed virtual desktop (CreateProcessW with lpDesktop = WinSta0\\<desktop>). Optionally waits for its first window. Returns pid and window info.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "desktop": { "type": "string" },
                    "path": { "type": "string", "description": "Executable path (absolute, or relative to the server's working directory)." },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "cwd": { "type": "string" },
                    "wait": { "type": "boolean", "default": true },
                    "timeout_ms": { "type": "integer", "default": 10000 }
                },
                "required": ["desktop", "path"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_screenshot",
            "description": "Capture a window on a managed virtual desktop (Windows: PrintWindow with PW_RENDERFULLCONTENT; macOS: screencapture -l, needs Screen Recording) and return it as a PNG image content block plus a text metadata block.",
            "inputSchema": {
                "type": "object",
                "properties": { "window": hwnd_schema, "desktop": { "type": "string" } },
                "required": ["window"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_scan",
            "description": "UI Automation scan of a window on a managed virtual desktop: interactive controls with type, name, automation id, rect (clipped to the client area), enabled, capability flags and Edit value.",
            "inputSchema": {
                "type": "object",
                "properties": { "window": hwnd_schema, "desktop": { "type": "string" }, "max_controls": { "type": "integer", "default": 400 } },
                "required": ["window"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_find",
            "description": "Scan the window's controls and match a natural-language query (or an automation id) with PrimaPoint's rules: exact 100, contains 82+n, contained 68+n; decisive hit needs top ≥ 82 and ≥ 6 ahead of the runner-up. Returns the matched control or the top candidates.",
            "inputSchema": {
                "type": "object",
                "properties": { "window": hwnd_schema, "query": { "type": "string" }, "desktop": { "type": "string" }, "max_controls": { "type": "integer", "default": 400 } },
                "required": ["window", "query"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_act",
            "description": "Find a control in the window, probe its stability (two scans settle_ms apart, ≤ 4 px movement), perform the action (Windows: Invoke → Toggle → SelectionItem → LegacyIAccessible → client-relative PostMessage click, set_value = ValuePattern.SetValue; macOS: AXPress / AXValue via the Accessibility API), then rescan and report whether the window's control signature changed.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "window": hwnd_schema,
                    "query": { "type": "string" },
                    "action": { "type": "string", "enum": ["invoke", "set_value"], "default": "invoke" },
                    "text": { "type": "string", "description": "Required for action = set_value." },
                    "desktop": { "type": "string" },
                    "settle_ms": { "type": "integer", "default": 120 },
                    "verify_ms": { "type": "integer", "default": 350 },
                    "max_controls": { "type": "integer", "default": 400 }
                },
                "required": ["window", "query"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_input",
            "description": "Post raw input to a window on a managed virtual desktop (client coordinates; Windows: PostMessage never SendInput — click / move / text WM_CHAR / key WM_KEYDOWN / release_key WM_KEYUP; macOS: CGEventPostToPid to the owning process — text is Unicode keyboard events, client coordinates are relative to the CG window frame from its top-left corner, needs Accessibility).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "window": hwnd_schema,
                    "kind": { "type": "string", "enum": ["click", "move", "text", "key", "release_key"] },
                    "x": { "type": "integer" },
                    "y": { "type": "integer" },
                    "button": { "type": "string", "enum": ["left", "right"], "default": "left" },
                    "text": { "type": "string" },
                    "key": { "type": "string" },
                    "desktop": { "type": "string" }
                },
                "required": ["window", "kind"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_close",
            "description": "Terminate a process launched by this server (TerminateProcess).",
            "inputSchema": {
                "type": "object",
                "properties": { "pid": { "type": "integer" }, "desktop": { "type": "string" } },
                "required": ["pid"],
                "additionalProperties": false
            }
        },
        {
            "name": "vd_close_desktop",
            "description": "Close a managed virtual desktop: terminates the processes this server launched on it (unless kill_processes = false) and releases the desktop handle. On an attached desktop (vd_attach) this only detaches: the desktop itself and the processes launched by other sessions are left untouched.",
            "inputSchema": {
                "type": "object",
                "properties": { "desktop": { "type": "string" }, "kill_processes": { "type": "boolean", "default": true } },
                "required": ["desktop"],
                "additionalProperties": false
            }
        }
    ])
}

// ---------------------------------------------------------------------------
// Session state (control plane)
// ---------------------------------------------------------------------------

struct ManagedDesktop {
    desktop: Desktop,
    /// Processes launched by *this* session on the desktop.
    pids: Vec<u32>,
    /// `true` when the desktop was opened with `vd_attach` (owned by another
    /// process, e.g. a harness task): closing only detaches, never destroys.
    attached: bool,
}

pub struct ToolOutput {
    pub content: Vec<Value>,
    pub is_error: bool,
}

impl ToolOutput {
    fn ok(value: Value) -> Self {
        Self { content: vec![json_text(&value)], is_error: false }
    }
    fn err(message: impl Into<String>) -> Self {
        Self { content: vec![text_content(message.into())], is_error: true }
    }
}

pub struct Session {
    desktops: Vec<ManagedDesktop>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self { desktops: Vec::new() }
    }

    fn desktop(&self, name: &str) -> std::result::Result<&ManagedDesktop, String> {
        self.desktops
            .iter()
            .find(|d| d.desktop.name() == name)
            .ok_or_else(|| format!("unknown desktop {name:?} (open one with vd_open; see vd_list)"))
    }

    fn desktop_mut(&mut self, name: &str) -> std::result::Result<&mut ManagedDesktop, String> {
        self.desktops
            .iter_mut()
            .find(|d| d.desktop.name() == name)
            .ok_or_else(|| format!("unknown desktop {name:?} (open one with vd_open; see vd_list)"))
    }

    /// Resolve `window` (+ optional `desktop`) to an owned (desktop name, hwnd).
    /// The handle must belong to a window currently on a managed desktop, so a
    /// stray handle can never make the server touch the user's own windows.
    fn resolve_window(&self, args: &Value) -> std::result::Result<(String, i64), String> {
        let hwnd = arg_i64(args, "window")?;
        let wanted = arg_str_opt(args, "desktop")?;
        let candidates: Vec<&ManagedDesktop> = match &wanted {
            Some(name) => vec![self.desktop(name)?],
            None => self.desktops.iter().collect(),
        };
        for d in candidates {
            let windows = d.desktop.windows().map_err(|e| e.to_string())?;
            if windows.iter().any(|w| w.hwnd == hwnd) {
                return Ok((d.desktop.name().to_string(), hwnd));
            }
        }
        Err(format!(
            "window 0x{hwnd:x} is not on a managed virtual desktop (open one with vd_open and launch the app with vd_launch)"
        ))
    }

    /// Execute one tool by name. Unknown tools are a protocol error and are
    /// filtered before this function is called.
    pub fn call_tool(&mut self, name: &str, args: &Value) -> std::result::Result<ToolOutput, String> {
        let args = if args.is_object() { args.clone() } else if args.is_null() { json!({}) } else { return Err("arguments must be an object".into()) };
        let res = match name {
            "vd_status" => self.vd_status(&args),
            "vd_open" => self.vd_open(&args),
            "vd_list" => self.vd_list(&args),
            "vd_attach" => self.vd_attach(&args),
            "vd_windows" => self.vd_windows(&args),
            "vd_launch" => self.vd_launch(&args),
            "vd_screenshot" => self.vd_screenshot(&args),
            "vd_scan" => self.vd_scan(&args),
            "vd_find" => self.vd_find(&args),
            "vd_act" => self.vd_act(&args),
            "vd_input" => self.vd_input(&args),
            "vd_close" => self.vd_close(&args),
            "vd_close_desktop" => self.vd_close_desktop(&args),
            other => Err(format!("unknown tool {other:?}")),
        };
        Ok(res.unwrap_or_else(ToolOutput::err))
    }

    fn vd_status(&self, _args: &Value) -> std::result::Result<ToolOutput, String> {
        let mut desktops = Vec::new();
        let mut window_count = 0usize;
        for d in &self.desktops {
            let n = d.desktop.visible_windows().map(|w| w.len()).unwrap_or(0);
            window_count += n;
            desktops.push(json!({
                "name": d.desktop.name(),
                "qualified_name": d.desktop.qualified_name(),
                "windows": n,
                "pids": d.pids,
                "attached": d.attached,
            }));
        }
        Ok(ToolOutput::ok(json!({
            "server": SERVER_NAME,
            "version": VERSION,
            "platform": std::env::consts::OS,
            "platform_supported": vdmcp_core::platform_supported(),
            "uia_supported": vdmcp_uia::platform_supported(),
            "desktops": desktops,
            "window_count": window_count,
        })))
    }

    fn vd_open(&mut self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let name = match arg_str_opt(args, "name")? {
            Some(n) => {
                if !vdmcp_core::is_vdmcp_desktop_name(&n) {
                    return Err(format!(
                        "invalid desktop name {n:?}: expected vdmcp-<name> where <name> is 1–{} ASCII letters, digits, '-', '_' or '.'",
                        vdmcp_core::VDMCP_DESKTOP_SUFFIX_MAX
                    ));
                }
                if self.desktops.iter().any(|d| d.desktop.name() == n) {
                    return Err(format!("desktop {n:?} is already managed by this session"));
                }
                n
            }
            None => Desktop::unique_name("vdmcp"),
        };
        let desktop = Desktop::create(&name).map_err(|e| e.to_string())?;
        let verified = desktop.verify().map_err(|e| e.to_string())?;
        let qualified = desktop.qualified_name();
        self.desktops.push(ManagedDesktop { desktop, pids: Vec::new(), attached: false });
        Ok(ToolOutput::ok(json!({ "ok": true, "desktop": name, "qualified_name": qualified, "verified": verified, "attached": false })))
    }

    fn vd_list(&self, _args: &Value) -> std::result::Result<ToolOutput, String> {
        let list: Vec<Value> = self
            .desktops
            .iter()
            .map(|d| json!({ "name": d.desktop.name(), "qualified_name": d.desktop.qualified_name(), "pids": d.pids, "attached": d.attached }))
            .collect();
        Ok(ToolOutput::ok(json!({ "desktops": list })))
    }

    /// Attach to a desktop created by another session/process in the same
    /// window station (e.g. a harness task desktop or a `vd_open {name}`
    /// desktop). Ownership stays with the creator: `vd_close_desktop` on an
    /// attached desktop only detaches.
    fn vd_attach(&mut self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let name = arg_str(args, "desktop")?;
        if !vdmcp_core::is_vdmcp_desktop_name(&name) {
            return Err(format!(
                "desktop {name:?} cannot be attached: only vdmcp-<name> desktops created by vd_open / vd_task_start may be attached"
            ));
        }
        if self.desktops.iter().any(|d| d.desktop.name() == name) {
            return Err(format!("desktop {name:?} is already managed by this session (attached or opened)"));
        }
        let desktop = Desktop::open(&name).map_err(|e| {
            format!("cannot open desktop {name:?} (is the session that created it still running?): {e}")
        })?;
        let verified = desktop.verify().map_err(|e| e.to_string())?;
        if verified != name {
            return Err(format!("desktop name mismatch after attach: expected {name:?}, got {verified:?}"));
        }
        let windows = desktop.visible_windows().map_err(|e| e.to_string())?.len();
        let qualified = desktop.qualified_name();
        self.desktops.push(ManagedDesktop { desktop, pids: Vec::new(), attached: true });
        Ok(ToolOutput::ok(json!({
            "ok": true,
            "desktop": name,
            "qualified_name": qualified,
            "verified": verified,
            "attached": true,
            "windows": windows,
        })))
    }

    fn vd_windows(&self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let name = arg_str(args, "desktop")?;
        let d = self.desktop(&name)?;
        let windows = d.desktop.visible_windows().map_err(|e| e.to_string())?;
        Ok(ToolOutput::ok(json!({ "desktop": name, "count": windows.len(), "windows": windows })))
    }

    fn vd_launch(&mut self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let name = arg_str(args, "desktop")?;
        let path = arg_str(args, "path")?;
        let extra = arg_str_array_opt(args, "args")?.unwrap_or_default();
        let cwd = arg_str_opt(args, "cwd")?;
        let wait = arg_bool_opt(args, "wait", true)?;
        let timeout_ms = arg_u64_opt(args, "timeout_ms", 10_000)?;

        let exe = std::fs::canonicalize(&path).map_err(|e| format!("executable not found: {path} ({e})"))?;
        let cwd_path = match cwd {
            Some(c) => Some(std::path::PathBuf::from(c)),
            None => None,
        };
        let d = self.desktop_mut(&name)?;
        let started = Instant::now();
        let pid = d.desktop.launch(&exe, &extra, cwd_path.as_deref()).map_err(|e| e.to_string())?;
        d.pids.push(pid);
        let mut window: Option<WindowInfo> = None;
        if wait {
            window = d.desktop.wait_for_window(pid, Duration::from_millis(timeout_ms)).map_err(|e| e.to_string())?;
        }
        Ok(ToolOutput::ok(json!({
            "ok": true,
            "desktop": name,
            "pid": pid,
            "window": window,
            "waited_ms": started.elapsed().as_millis() as u64,
        })))
    }

    fn vd_screenshot(&self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let (desktop_name, hwnd) = self.resolve_window(args)?;
        let d = self.desktop(&desktop_name)?;
        let frame = d.desktop.capture(hwnd).map_err(|e| e.to_string())?;
        let colours = frame.distinct_colours();
        let png = frame.to_png().map_err(|e| e.to_string())?;
        let meta = json!({
            "ok": true,
            "desktop": desktop_name,
            "window": hwnd,
            "width": frame.width,
            "height": frame.height,
            "bytes": png.len(),
            "distinct_colours": colours,
        });
        Ok(ToolOutput {
            content: vec![
                json!({ "type": "image", "data": b64_encode(&png), "mimeType": "image/png" }),
                json_text(&meta),
            ],
            is_error: false,
        })
    }

    fn scan_controls(&self, hwnd: i64, max_controls: usize) -> std::result::Result<(vdmcp_uia::Uia, Vec<vdmcp_uia::Control>), String> {
        let uia = vdmcp_uia::Uia::new().map_err(|e| e.to_string())?;
        let controls = uia.scan(hwnd, max_controls).map_err(|e| e.to_string())?;
        Ok((uia, controls))
    }

    fn vd_scan(&self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let (desktop_name, hwnd) = self.resolve_window(args)?;
        let max_controls = arg_u64_opt(args, "max_controls", 400)? as usize;
        let (_uia, controls) = self.scan_controls(hwnd, max_controls)?;
        Ok(ToolOutput::ok(json!({
            "ok": true,
            "desktop": desktop_name,
            "window": hwnd,
            "count": controls.len(),
            "controls": controls,
        })))
    }

    fn vd_find(&self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let (desktop_name, hwnd) = self.resolve_window(args)?;
        let query = arg_str(args, "query")?;
        let max_controls = arg_u64_opt(args, "max_controls", 400)? as usize;
        let (_uia, controls) = self.scan_controls(hwnd, max_controls)?;
        let m = vdmcp_uia::match_control(&query, &controls);
        Ok(ToolOutput::ok(json!({
            "ok": true,
            "desktop": desktop_name,
            "window": hwnd,
            "query": query,
            "found": m.found,
            "score": m.score,
            "candidates": m.candidates,
            "top": m.top,
            "total": m.total,
        })))
    }

    fn vd_act(&self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let (desktop_name, hwnd) = self.resolve_window(args)?;
        let query = arg_str(args, "query")?;
        let action = arg_str_opt(args, "action")?.unwrap_or_else(|| "invoke".into());
        let settle_ms = arg_u64_opt(args, "settle_ms", 120)?;
        let verify_ms = arg_u64_opt(args, "verify_ms", 350)?;
        let max_controls = arg_u64_opt(args, "max_controls", 400)? as usize;

        let (uia, controls) = self.scan_controls(hwnd, max_controls)?;
        let m = vdmcp_uia::match_control(&query, &controls);
        let Some(control) = m.found.clone() else {
            return Ok(ToolOutput::err(format!(
                "no decisive match for {query:?}; top candidates: {}",
                serde_json::to_string(&m.top).unwrap_or_default()
            )));
        };
        if !control.enabled {
            return Ok(ToolOutput::err(format!("control {:?} is disabled", control.name)));
        }
        let probe = uia.probe(hwnd, &control, settle_ms).map_err(|e| e.to_string())?;
        if !probe.stable {
            return Ok(ToolOutput::err(format!(
                "control did not pass the stability probe ({}); try again after the window settles",
                probe.reason
            )));
        }
        let signature_before = uia.signature(hwnd).map_err(|e| e.to_string())?;
        let outcome = match action.as_str() {
            "invoke" => uia.invoke(hwnd, &control).map_err(|e| e.to_string())?,
            "set_value" => {
                let text = arg_str(args, "text")?;
                uia.set_value(hwnd, &control, &text).map_err(|e| e.to_string())?
            }
            other => return Err(format!("unknown action {other:?} (use \"invoke\" or \"set_value\")")),
        };
        std::thread::sleep(Duration::from_millis(verify_ms));
        let signature_after = uia.signature(hwnd).map_err(|e| e.to_string())?;
        // Rescan for a fresh read-back of the acted control.
        let after = uia.scan(hwnd, max_controls).map_err(|e| e.to_string())?;
        let after_control = after
            .iter()
            .find(|c| {
                c.control_type == control.control_type
                    && c.name == control.name
                    && c.automation_id == control.automation_id
            })
            .cloned();
        let m_after = vdmcp_uia::match_control(&query, &after);
        Ok(ToolOutput::ok(json!({
            "ok": true,
            "desktop": desktop_name,
            "window": hwnd,
            "action": action,
            "control": control,
            "method": outcome.method,
            "probe": { "stable": probe.stable, "moved_px": probe.moved_px, "reason": probe.reason },
            "signature_before": signature_before,
            "signature_after": signature_after,
            "changed": signature_before != signature_after,
            "after_control": after_control,
            "match_score_after": m_after.score,
            "match_found_after": m_after.found.is_some(),
        })))
    }

    fn vd_input(&self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let (desktop_name, hwnd) = self.resolve_window(args)?;
        let kind = arg_str(args, "kind")?;
        let d = self.desktop(&desktop_name)?;
        let detail = match kind.as_str() {
            "click" => {
                let x = arg_i64(args, "x")? as i32;
                let y = arg_i64(args, "y")? as i32;
                let button = match arg_str_opt(args, "button")?.as_deref().unwrap_or("left") {
                    "left" => MouseButton::Left,
                    "right" => MouseButton::Right,
                    other => return Err(format!("unknown button {other:?} (use \"left\" or \"right\")")),
                };
                d.desktop.click_client(hwnd, x, y, button).map_err(|e| e.to_string())?;
                json!({ "kind": "click", "x": x, "y": y, "button": button })
            }
            "move" => {
                let x = arg_i64(args, "x")? as i32;
                let y = arg_i64(args, "y")? as i32;
                d.desktop.move_client(hwnd, x, y).map_err(|e| e.to_string())?;
                json!({ "kind": "move", "x": x, "y": y })
            }
            "text" => {
                let text = arg_str(args, "text")?;
                let sent = d.desktop.type_text(hwnd, &text).map_err(|e| e.to_string())?;
                json!({ "kind": "text", "chars": sent })
            }
            "key" => {
                let key = arg_str(args, "key")?;
                d.desktop.press_key(hwnd, &key).map_err(|e| e.to_string())?;
                json!({ "kind": "key", "key": key })
            }
            "release_key" => {
                let key = arg_str(args, "key")?;
                d.desktop.release_key(hwnd, &key).map_err(|e| e.to_string())?;
                json!({ "kind": "release_key", "key": key })
            }
            other => return Err(format!("unknown input kind {other:?} (use click | move | text | key | release_key)")),
        };
        Ok(ToolOutput::ok(json!({ "ok": true, "desktop": desktop_name, "window": hwnd, "detail": detail })))
    }

    fn vd_close(&mut self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let pid = arg_i64(args, "pid")?;
        if pid <= 0 || pid > i64::from(u32::MAX) {
            return Err(format!("invalid pid {pid}"));
        }
        let pid = pid as u32;
        let wanted = arg_str_opt(args, "desktop")?;
        let mut killed = false;
        for d in &mut self.desktops {
            if let Some(n) = &wanted {
                if d.desktop.name() != n {
                    continue;
                }
            }
            if d.pids.contains(&pid) {
                Desktop::kill(pid).map_err(|e| e.to_string())?;
                d.pids.retain(|p| *p != pid);
                killed = true;
            }
        }
        if !killed {
            return Err(format!("pid {pid} was not launched by this session"));
        }
        Ok(ToolOutput::ok(json!({ "ok": true, "pid": pid })))
    }

    fn vd_close_desktop(&mut self, args: &Value) -> std::result::Result<ToolOutput, String> {
        let name = arg_str(args, "desktop")?;
        let kill = arg_bool_opt(args, "kill_processes", true)?;
        let idx = self
            .desktops
            .iter()
            .position(|d| d.desktop.name() == name)
            .ok_or_else(|| format!("unknown desktop {name:?}"))?;
        // Only processes launched by *this* session are candidates; on an
        // attached desktop the harness-owned processes are not in `pids`.
        let mut killed = Vec::new();
        if kill {
            for &pid in &self.desktops[idx].pids {
                if Desktop::kill(pid).is_ok() {
                    killed.push(pid);
                }
            }
        }
        let attached = self.desktops[idx].attached;
        // Dropping the handle closes a desktop this session created once the
        // last handle is released; for an attached desktop it only detaches,
        // the owner keeps the desktop alive.
        self.desktops.remove(idx);
        Ok(ToolOutput::ok(json!({
            "ok": true,
            "desktop": name,
            "attached": attached,
            "detached": attached,
            "killed": killed,
        })))
    }
}

// ---------------------------------------------------------------------------
// MCP / JSON-RPC 2.0 protocol layer
// ---------------------------------------------------------------------------

pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

fn error_response(id: Value, code: i64, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }).to_string()
}

pub struct Server {
    pub session: Session,
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

impl Server {
    pub fn new() -> Self {
        Self { session: Session::new() }
    }

    /// Handle one newline-delimited JSON-RPC message. Returns the response
    /// line, or `None` for notifications and non-request messages.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => return Some(error_response(Value::Null, -32700, &format!("parse error: {e}"))),
        };
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        if method.is_empty() {
            // A response to a server→client request (we never send any) — ignore.
            return None;
        }
        // Notifications carry no id and must not be answered.
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        if msg.get("id").is_none() {
            return None;
        }
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let response = match self.dispatch(method, &params) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(e) => {
                return Some(error_response(id, e.code, &e.message));
            }
        };
        Some(response.to_string())
    }

    fn dispatch(&mut self, method: &str, params: &Value) -> std::result::Result<Value, RpcError> {
        match method {
            "initialize" => {
                let client_version = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or(DEFAULT_PROTOCOL_VERSION);
                Ok(json!({
                    "protocolVersion": client_version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": SERVER_NAME, "version": VERSION },
                    "instructions": "VirtualDesktopMCP: create a virtual desktop with vd_open, launch programs on it with vd_launch, inspect with vd_windows / vd_screenshot / vd_scan / vd_find, act with vd_act or vd_input, and clean up with vd_close / vd_close_desktop. On Windows a desktop is a private hidden desktop object (WinSta0). On macOS a desktop is a shared-desktop session: apps appear on the current user desktop and need Accessibility + Screen Recording TCC permissions. vd_attach joins an existing vdmcp-<pid>-<n> desktop created by another session (for example a harness task desktop); vd_close_desktop only detaches from it."
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tool_defs() })),
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| RpcError::new(-32602, "tools/call requires params.name"))?;
                if !TOOL_NAMES.contains(&name) {
                    return Err(RpcError::new(-32602, format!("unknown tool {name:?}")));
                }
                let args = params.get("arguments").cloned().unwrap_or(Value::Null);
                match self.session.call_tool(name, &args) {
                    Ok(out) => Ok(json!({ "content": out.content, "isError": out.is_error })),
                    Err(msg) => Ok(json!({ "content": [text_content(format!("invalid arguments for {name}: {msg}"))], "isError": true })),
                }
            }
            other => Err(RpcError::new(-32601, format!("method not found: {other}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(server: &mut Server, id: i64, method: &str, params: Value) -> Value {
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
        let resp = server.handle_line(&line).expect("response");
        let v: Value = serde_json::from_str(&resp).expect("json");
        assert_eq!(v["jsonrpc"], "2.0");
        assert_eq!(v["id"], id);
        v
    }

    #[test]
    fn base64_roundtrip_known_vectors() {
        assert_eq!(b64_encode(b""), "");
        assert_eq!(b64_encode(b"f"), "Zg==");
        assert_eq!(b64_encode(b"fo"), "Zm8=");
        assert_eq!(b64_encode(b"foo"), "Zm9v");
        assert_eq!(b64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn initialize_echoes_protocol_and_lists_tools() {
        let mut s = Server::new();
        let v = call(&mut s, 1, "initialize", json!({"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}));
        assert_eq!(v["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(v["result"]["serverInfo"]["name"], "vdmcp-mcp");
        assert_eq!(v["result"]["capabilities"]["tools"]["listChanged"], false);

        let v = call(&mut s, 2, "tools/list", json!({}));
        let tools = v["result"]["tools"].as_array().expect("tools array");
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), TOOL_NAMES.len());
        for name in TOOL_NAMES {
            assert!(names.contains(name), "missing tool {name}");
        }
        for t in tools {
            assert!(t["description"].as_str().map(|d| !d.is_empty()).unwrap_or(false));
            assert_eq!(t["inputSchema"]["type"], "object");
        }
    }

    #[test]
    fn notifications_get_no_response_and_unknown_methods_error() {
        let mut s = Server::new();
        assert!(s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        assert!(s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#).is_none());
        assert!(s.handle_line("").is_none());
        let v = call(&mut s, 3, "resources/list", json!({}));
        assert_eq!(v["error"]["code"], -32601);
        let v = call(&mut s, 4, "tools/call", json!({"name": "vd_nope", "arguments": {}}));
        assert_eq!(v["error"]["code"], -32602);
        let resp = s.handle_line("{not json").expect("parse error response");
        assert!(resp.contains("-32700"));
    }

    #[test]
    fn status_succeeds_without_desktops() {
        let mut s = Server::new();
        let v = call(&mut s, 1, "tools/call", json!({"name": "vd_status", "arguments": {}}));
        assert_eq!(v["result"]["isError"], false);
        let text = v["result"]["content"][0]["text"].as_str().unwrap();
        let meta: Value = serde_json::from_str(text).unwrap();
        assert_eq!(meta["server"], "vdmcp-mcp");
        assert_eq!(meta["desktops"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn bad_arguments_are_tool_errors_not_protocol_errors() {
        let mut s = Server::new();
        let v = call(&mut s, 1, "tools/call", json!({"name": "vd_windows", "arguments": {}}));
        assert_eq!(v["result"]["isError"], true);
        let msg = v["result"]["content"][0]["text"].as_str().unwrap();
        assert!(msg.contains("desktop"), "{msg}");
        let v = call(&mut s, 2, "tools/call", json!({"name": "vd_windows", "arguments": {"desktop": "nope"}}));
        assert_eq!(v["result"]["isError"], true);
        let msg = v["result"]["content"][0]["text"].as_str().unwrap();
        assert!(msg.contains("unknown desktop"), "{msg}");
    }

    #[test]
    fn attach_rejects_names_outside_the_vdmcp_scheme() {
        let mut s = Server::new();
        let long = format!("vdmcp-{}", "a".repeat(vdmcp_core::VDMCP_DESKTOP_SUFFIX_MAX + 1));
        let mut bads: Vec<&str> = vec![
            "Default",
            "Winlogon",
            "WinSta0\\Default",
            "vdmcp-",
            "VDMCP-1-0",
            "work-1-0",
            "vdmcp-a/b",
            "vdmcp-a b",
            "vdmcp-桌面",
            "",
        ];
        bads.push(&long);
        for (i, bad) in bads.iter().enumerate() {
            let v = call(&mut s, i as i64 + 1, "tools/call", json!({"name": "vd_attach", "arguments": {"desktop": bad}}));
            assert_eq!(v["result"]["isError"], true, "name {bad:?} must be refused");
            let msg = v["result"]["content"][0]["text"].as_str().unwrap();
            assert!(msg.contains("cannot be attached") || msg.contains("invalid") || msg.contains("missing"), "name {bad:?}: {msg}");
        }
        let v = call(&mut s, 99, "tools/call", json!({"name": "vd_attach", "arguments": {}}));
        assert_eq!(v["result"]["isError"], true);
    }

    #[test]
    fn attach_accepts_scheme_names_and_fails_cleanly_when_missing() {
        let mut s = Server::new();
        // Generated names, user-chosen names and longer custom names all pass
        // the name gate and fail only because no such desktop exists here.
        for (i, name) in ["vdmcp-424242-0", "vdmcp-editor", "vdmcp-build.2_x", "vdmcp-1"].iter().enumerate() {
            let v = call(&mut s, i as i64 + 1, "tools/call", json!({"name": "vd_attach", "arguments": {"desktop": name}}));
            assert_eq!(v["result"]["isError"], true);
            let msg = v["result"]["content"][0]["text"].as_str().unwrap();
            assert!(msg.contains("cannot open desktop"), "name {name:?}: {msg}");
        }
        // Failed attaches must not leave phantom entries behind.
        let v = call(&mut s, 90, "tools/call", json!({"name": "vd_list", "arguments": {}}));
        let text = v["result"]["content"][0]["text"].as_str().unwrap();
        let meta: Value = serde_json::from_str(text).unwrap();
        assert_eq!(meta["desktops"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn open_rejects_names_outside_the_vdmcp_scheme() {
        let mut s = Server::new();
        for (i, bad) in ["Default", "Winlogon", "vdmcp-", "work-1", "vdmcp-a b", "vdmcp-a\\b"].iter().enumerate() {
            let v = call(&mut s, i as i64 + 1, "tools/call", json!({"name": "vd_open", "arguments": {"name": bad}}));
            assert_eq!(v["result"]["isError"], true, "name {bad:?} must be refused");
            let msg = v["result"]["content"][0]["text"].as_str().unwrap();
            assert!(msg.contains("invalid desktop name"), "name {bad:?}: {msg}");
        }
        // A valid custom name passes validation; on platforms without a desktop
        // backend it then reports the platform as unsupported instead of an
        // invalid name.
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let v = call(&mut s, 50, "tools/call", json!({"name": "vd_open", "arguments": {"name": "vdmcp-editor"}}));
            assert_eq!(v["result"]["isError"], true);
            let msg = v["result"]["content"][0]["text"].as_str().unwrap();
            assert!(msg.contains("unsupported"), "{msg}");
        }
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn open_reports_unsupported_on_this_platform() {
        let mut s = Server::new();
        let v = call(&mut s, 1, "tools/call", json!({"name": "vd_open", "arguments": {}}));
        assert_eq!(v["result"]["isError"], true);
        let msg = v["result"]["content"][0]["text"].as_str().unwrap();
        assert!(msg.contains("unsupported"), "{msg}");
    }
}