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

## Alpha 2 — vdmcp-uia

```text
vdmcp desktop uia-smoke
  └─ vdmcp-uia
       Uia::new               CoInitializeEx(MTA) + CoCreateInstance(CUIAutomation8)
       scan(hwnd)             ElementFromHandle → FindAll(TreeScope_Descendants, TrueCondition)
                              → filter (type map incl. WinForms Pane by class, offscreen, ≥4px,
                                intersect client rect) → Control{name,type,automation_id,class,
                                native_hwnd, rect, clipped, enabled, invokable, toggleable,
                                selection_item, legacy_default, value}
       find(query)            pure match_control(): normalise → candidates → score → decisive
       probe(control, 120ms)  two rescans: ≤160px from original centre, ≤90px between scans,
                              stable if centre moves ≤ 4 px
       invoke(control)        InvokePattern → TogglePattern → SelectionItemPattern →
                              LegacyIAccessible DoDefaultAction → PostMessage click fallback
       set_value / get_value  ValuePattern SetValue / CurrentValue
       signature(hwnd)        hash of scanned control signatures (before/after verification)
```

Matching rules (ported from PrimaPoint `electron/uia.cjs` and covered by unit tests):
`100` exact name, `82 + min(10, len)` candidate inside name, `68 + min(12, len)` name
inside candidate; decisive = top ≥ 82 and ≥ 6 ahead of the runner-up. `automation_id` is
scored like a name. Punctuation includes 「」《》 in addition to PrimaPoint's set.
No `FromPoint` / `WindowFromPoint` anywhere (active-desktop semantics).
`Uia` is created and used on one thread; COM is uninitialised on drop when it was
initialised here.

## Next layers (not yet implemented)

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
