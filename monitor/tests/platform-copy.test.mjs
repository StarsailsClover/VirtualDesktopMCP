// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 28: unit tests for the platform-neutral copy table (src/copy.ts).
// Imported directly through Node's built-in TypeScript type stripping.

import { test } from "node:test";
import assert from "node:assert/strict";

import { detectPlatform, platformCopy } from "../src/copy.ts";

test("detectPlatform maps navigator-like probes to copy keys", () => {
  assert.equal(detectPlatform({ platform: "MacIntel", userAgent: "Mozilla/5.0 (Macintosh)" }), "darwin");
  assert.equal(detectPlatform({ platform: "Win32", userAgent: "Mozilla/5.0 (Windows NT 10.0)" }), "win32");
  assert.equal(detectPlatform({ platform: "Linux x86_64", userAgent: "Mozilla/5.0 (X11; Linux x86_64)" }), "linux");
  assert.equal(detectPlatform({}), "linux");
  assert.equal(detectPlatform(null), "linux");
  assert.equal(detectPlatform(undefined), "linux");
});

test("Windows copy is unchanged from the Windows-only strings", () => {
  const w = platformCopy("win32");
  assert.equal(w.desktopNoun, "私有桌面");
  assert.equal(w.newDesktop, "新建私有桌面");
  assert.equal(w.noDesktops, "还没有私有桌面。");
  assert.equal(w.launchPlaceholder, "exe 路径，如 C:\\Windows\\System32\\notepad.exe");
  assert.equal(w.launchButton, "在当前私有桌面启动");
  assert.equal(w.engineReady, "UIA 就绪");
  assert.equal(w.engineUnavailable, "UIA 不可用");
  assert.equal(w.scanTitle, "扫描控件（UIA）");
  assert.equal(w.scanEmpty, "这个窗口没有可访问的 UIA 控件。");
  assert.equal(w.isolationShort, "隔离输入与可见性，非安全沙箱");
  assert.equal(w.stageNoWindowText, "在「操作」中启动程序，窗口只会出现在这个私有桌面里。");
  assert.equal(w.planPlaceholder, '例如：[{"op":"launch","path":"C:\\\\path\\\\to\\\\app.exe"},{"op":"scan"}]');
});

test("macOS copy drops Windows-only wording", () => {
  const m = platformCopy("darwin");
  const all = Object.values(m).join("\n");
  assert.ok(!all.includes("私有桌面"), "no private-desktop wording on macOS");
  assert.ok(!all.includes("UIA"), "no UIA wording on macOS");
  assert.ok(!all.includes("exe 路径"), "no .exe placeholder on macOS");
  assert.ok(!all.includes("C:\\\\"), "no Windows path on macOS");
  assert.ok(!all.includes(".exe"), "no .exe example on macOS");
  assert.ok(!all.includes("主桌面"), "no main-desktop wording on macOS");
  assert.equal(m.desktopNoun, "桌面会话");
  assert.equal(m.newDesktop, "新建桌面会话");
  assert.equal(m.launchButton, "在当前桌面会话启动");
  assert.equal(m.engineReady, "AX 就绪");
  assert.equal(m.engineUnavailable, "AX 不可用");
  assert.equal(m.scanTitle, "扫描控件（AX）");
  assert.match(m.isolationNote, /共享桌面会话/);
  assert.match(m.launchPlaceholder, /^程序路径，如 \/usr\/bin\//);
  assert.match(m.planPlaceholder, /"path":"\/usr\/bin\//);
});

test("every platform has the same non-empty key set; env strings and unknown platforms resolve", () => {
  const win = platformCopy("win32");
  const mac = platformCopy("darwin");
  const other = platformCopy("freebsd");
  assert.deepEqual(Object.keys(win).sort(), Object.keys(mac).sort());
  assert.deepEqual(Object.keys(win).sort(), Object.keys(other).sort());
  for (const [name, table] of [
    ["win32", win],
    ["darwin", mac],
    ["linux", other],
  ]) {
    for (const [key, value] of Object.entries(table)) {
      assert.equal(typeof value, "string", `${name}.${key}`);
      assert.ok(value.length > 0, `${name}.${key} is empty`);
    }
  }
  assert.equal(platformCopy("darwin"), mac);
  assert.equal(platformCopy("macos"), mac);
  assert.equal(platformCopy("windows").engineReady, "UIA 就绪");
  assert.equal(platformCopy("linux"), other);
  assert.equal(platformCopy(undefined), other);
  assert.equal(other.desktopNoun, "桌面");
  assert.match(other.unsupportedBanner, /Windows 与 macOS/);
  assert.match(win.unsupportedBanner, /仅支持 Windows/);
});
