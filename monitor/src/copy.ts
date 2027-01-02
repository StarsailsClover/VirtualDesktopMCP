// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 28: platform-neutral UI copy.
//
// The renderer runs on Windows and macOS with very different desktop models
// (private WinSta desktops vs. the shared macOS desktop session) and scanning
// engines (UIA vs. AXUIElement). Every user-facing string that names a
// platform concept lives in this table so the UI stops showing Windows-only
// wording on macOS. Strings are plain data — the module has no DOM access
// except `hostPlatform()`, so Node tests can import it directly.

export type PlatformKey = "win32" | "darwin" | "linux";

export interface PlatformCopy {
  /** Noun for a managed desktop (`vdmcp-<pid>-<n>`). */
  desktopNoun: string;
  /** "New desktop" action label (palette, sidebar tooltip, empty stage button). */
  newDesktop: string;
  /** Sidebar empty state. */
  noDesktops: string;
  /** Empty-stage heading. */
  stageEmptyTitle: string;
  /** Empty-stage body before any desktop exists. */
  stageAgentText: string;
  /** Empty-stage body when the desktop has no windows yet. */
  stageNoWindowText: string;
  /** Banner on platforms without a desktop backend. */
  unsupportedBanner: string;
  /** Sidebar footer note (visible text). */
  isolationShort: string;
  /** Sidebar footer note (tooltip). */
  isolationNote: string;
  /** Actions drawer: launch path placeholder. */
  launchPlaceholder: string;
  /** Actions drawer: launch button with a desktop selected. */
  launchButton: string;
  /** Actions drawer: launch button without a desktop. */
  launchNoDesktop: string;
  /** Actions drawer footer: scan engine ready. */
  engineReady: string;
  /** Actions drawer footer: scan engine unavailable. */
  engineUnavailable: string;
  /** Dock scan button tooltip. */
  scanTitle: string;
  /** Dock empty controls state. */
  scanEmpty: string;
  /** Task console plan textarea placeholder. */
  planPlaceholder: string;
}

const WINDOWS_COPY: PlatformCopy = {
  desktopNoun: "私有桌面",
  newDesktop: "新建私有桌面",
  noDesktops: "还没有私有桌面。",
  stageEmptyTitle: "还没有私有桌面",
  stageAgentText: "供 Agent 启动程序并操作窗口，不占用你的主桌面。",
  stageNoWindowText: "在「操作」中启动程序，窗口只会出现在这个私有桌面里。",
  unsupportedBanner: "当前系统不支持私有桌面（仅支持 Windows）。",
  isolationShort: "隔离输入与可见性，非安全沙箱",
  isolationNote: "私有桌面只隔离窗口的输入与可见性，不是安全沙箱；不会占用你主桌面的鼠标和键盘。",
  launchPlaceholder: "exe 路径，如 C:\\Windows\\System32\\notepad.exe",
  launchButton: "在当前私有桌面启动",
  launchNoDesktop: "先新建或选择一个桌面",
  engineReady: "UIA 就绪",
  engineUnavailable: "UIA 不可用",
  scanTitle: "扫描控件（UIA）",
  scanEmpty: "这个窗口没有可访问的 UIA 控件。",
  planPlaceholder: '例如：[{"op":"launch","path":"C:\\\\path\\\\to\\\\app.exe"},{"op":"scan"}]',
};

const MACOS_COPY: PlatformCopy = {
  desktopNoun: "桌面会话",
  newDesktop: "新建桌面会话",
  noDesktops: "还没有桌面会话。",
  stageEmptyTitle: "还没有桌面会话",
  stageAgentText: "供 Agent 启动程序并操作窗口，运行在当前用户的共享桌面会话中。",
  stageNoWindowText: "在「操作」中启动程序，窗口会出现在当前桌面会话里。",
  unsupportedBanner: "当前系统不支持桌面后端（支持 Windows 与 macOS）。",
  isolationShort: "共享桌面会话，非安全沙箱",
  isolationNote: "macOS 使用当前用户的共享桌面会话：窗口会出现在你可见的桌面上，不做输入与可见性隔离，也不是安全沙箱。",
  launchPlaceholder: "程序路径，如 /usr/bin/say",
  launchButton: "在当前桌面会话启动",
  launchNoDesktop: "先新建或选择一个桌面会话",
  engineReady: "AX 就绪",
  engineUnavailable: "AX 不可用",
  scanTitle: "扫描控件（AX）",
  scanEmpty: "这个窗口没有可访问的 AX 控件。",
  planPlaceholder: '例如：[{"op":"launch","path":"/usr/bin/say"},{"op":"scan"}]',
};

const OTHER_COPY: PlatformCopy = {
  desktopNoun: "桌面",
  newDesktop: "新建桌面",
  noDesktops: "还没有桌面。",
  stageEmptyTitle: "还没有桌面",
  stageAgentText: "供 Agent 启动程序并操作窗口。",
  stageNoWindowText: "在「操作」中启动程序，窗口会出现在这个桌面里。",
  unsupportedBanner: "当前系统不支持桌面后端（支持 Windows 与 macOS）。",
  isolationShort: "非安全沙箱",
  isolationNote: "桌面后端在当前系统不可用。",
  launchPlaceholder: "可执行文件路径",
  launchButton: "在当前桌面启动",
  launchNoDesktop: "先新建或选择一个桌面",
  engineReady: "后端就绪",
  engineUnavailable: "后端不可用",
  scanTitle: "扫描控件",
  scanEmpty: "这个窗口没有可访问的控件。",
  planPlaceholder: '例如：[{"op":"launch","path":"/path/to/app"},{"op":"scan"}]',
};

/** Map a navigator-like probe (platform / userAgent) to a copy key. */
export function detectPlatform(nav?: { platform?: string; userAgent?: string } | null): PlatformKey {
  const probe = `${nav?.platform ?? ""} ${nav?.userAgent ?? ""}`;
  if (/Win/i.test(probe)) return "win32";
  if (/Mac/i.test(probe)) return "darwin";
  return "linux";
}

/** Platform key of the renderer host; safe to call outside a browser. */
export function hostPlatform(): PlatformKey {
  if (typeof navigator === "undefined") return "linux";
  return detectPlatform({ platform: navigator.platform, userAgent: navigator.userAgent });
}

/** Copy table for a platform key or a Rust-style env.platform string. */
export function platformCopy(platform: string | undefined | null): PlatformCopy {
  const key = String(platform ?? "").toLowerCase();
  if (key === "darwin" || key === "macos") return MACOS_COPY;
  if (key === "win32" || key === "windows") return WINDOWS_COPY;
  return OTHER_COPY;
}
