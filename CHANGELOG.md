# Changelog

<!-- GitHub@StarsailsClover -->

## v26.0 Alpha 1 — 2026-12-21

- Workspace `VirtualDesktopMCP` (AGPLNC-3.0): `vdmcp-core`, `vdmcpd` (`vdmcp`), `vdmcp-target`.
- `vdmcp-core`: create / verify / close a private desktop object; launch a program with `lpDesktop = WinSta0\<name>`; enumerate its top-level windows; capture a window with `PrintWindow(PW_RENDERFULLCONTENT)` → RGBA → PNG; post client-area mouse / character / key messages with `PostMessageW`; terminate launched processes; enumerate desktops in the window station; leak-check against the user's desktop.
- `vdmcp`: `doctor`, `desktop list`, `desktop smoke` (end-to-end self test with JSON report).
- `vdmcp-target`: probe window for the smoke test.
- Non-Windows builds compile with an `Unsupported` stub.
