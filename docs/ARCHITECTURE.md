# Architecture

<!-- GitHub@StarsailsClover -->

## Alpha 1 — desktop backend

```text
vdmcp (CLI)
  └─ vdmcp-core
       Desktop::create          CreateDesktopW("VD-<pid>-<n>") in WinSta0
       Desktop::launch          CreateProcessW with STARTUPINFOW.lpDesktop = "WinSta0\<name>"
       Desktop::windows         EnumDesktopWindows (pid, title, rect, visible)
       Desktop::capture         GetWindowDC + CreateCompatibleDC/Bitmap + PrintWindow(PW_RENDERFULLCONTENT)
                                + GetDIBits (top-down 32bpp BI_RGB) → BGRA→RGBA → PNG
       Desktop::click_client    PostMessageW: WM_MOUSEMOVE → WM_LBUTTONDOWN/UP (client coords)
       Desktop::type_text       PostMessageW: WM_CHAR per character (newline → '\r')
       Desktop::press_key       PostMessageW: WM_KEYDOWN (release_key sends WM_KEYUP)
```

Why not `SendInput`: it injects at the session input queue and lands on the
*active* desktop — on a private desktop it would hit the user's screen. Why not
screen-DC capture: the private desktop is never composited.

Why one `WM_CHAR` per character and one `WM_KEYDOWN` per key: a normal message
loop calls `TranslateMessage`, which synthesises `WM_CHAR` from key messages;
posting both double-delivers every character.

Thread safety: handles are stored as integers inside `Desktop` and `WindowInfo`
(`hwnd: i64`), so values are `Send + Sync` without `unsafe impl`.

## Next layers (not in Alpha 1)

- `vdmcp-uia`: Rust `IUIAutomation` client on a dedicated STA thread; scans the
  window's control tree, matches text, probes stability, performs semantic
  actions (Invoke/Toggle/SelectionItem/LegacyIAccessible) and verifies after.
  Active-desktop-only helpers (`AutomationElement.FromPoint`, `WindowFromPoint`)
  are avoided; occlusion is judged inside the private desktop (Z-order +
  client-rect containment).
- `vdmcp-mcp`: stdio MCP server (`rmcp`) exposing `vd_*` tools.
- `vdmcp-harness`: DolaLike-derived agent loop launched with
  `lpDesktop = WinSta0\<name>` so its children inherit the private desktop;
  it connects back to the same MCP tool surface as a client.

## Measured quirks (Windows 11 10.0.28020, 125% scaling)

- `EnumDesktopWindows` on a freshly created desktop with **no windows yet**
  returns FALSE / ERROR_INVALID_HANDLE (6). After a GUI process is launched on
  it, the same call succeeds. `Desktop::windows()` therefore treats an empty
  result as zero windows.
- `PostMessage` mouse coordinates are interpreted by the target in **its own**
  DPI context. A DPI-unaware target sees client coordinates divided by the
  scale factor (125% → 60,40 arrives as 48,32). Both `vdmcp` and `vdmcp-target`
  are Per-Monitor-V2 DPI aware, so coordinates are physical pixels.
