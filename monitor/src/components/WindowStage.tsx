// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// Stage: one window title + plain text window tabs + the preview canvas.
// Capture / scan live in the dock toolbar; actions & commands are on-demand.

import {
  AppWindow,
  Camera,
  CircleAlert,
  LoaderCircle,
  Monitor,
  Play,
  Search,
  SlidersHorizontal,
} from "lucide-react";
import type { Control, DesktopInfo, ShotMeta, WindowInfo } from "../types";
import { hwndHex, shortTitle } from "../api";

import { hostPlatform, platformCopy } from "../copy";

// Shortcut hint follows the host convention: ⌘ K on macOS, Ctrl K elsewhere.
const IS_MAC = hostPlatform() === "darwin";
const PALETTE_HINT = IS_MAC ? "⌘ K" : "Ctrl K";
const COPY = platformCopy(hostPlatform());

export interface ShotState {
  url: string;
  meta: ShotMeta;
  at: number;
  seq: number;
}

export type ActionSection = "find" | "input" | "launch";

interface Props {
  desktop: string | null;
  desktopInfo: DesktopInfo | null;
  windows: WindowInfo[];
  hwnd: number | null;
  shot: ShotState | null;
  controls: Control[] | null;
  busy: string | null;
  error: string | null;
  platformSupported: boolean;
  onSelectWindow: (hwnd: number) => void;
  onCapture: () => void;
  onNewDesktop: () => void;
  onFocusLaunch: () => void;
  onOpenActions: (section: ActionSection) => void;
  onOpenPalette: () => void;
}

function controlStateText(c: Control): string {
  if (c.toggleable && c.toggle_state) {
    const map: Record<string, string> = { on: "已开启", off: "已关闭", indeterminate: "不确定" };
    return map[c.toggle_state] ?? c.toggle_state;
  }
  if (!c.enabled) return "已禁用";
  if (c.invokable) return "可调用";
  if (c.value) return "有内容";
  return "—";
}

export { controlStateText };

export function WindowStage(props: Props) {
  const {
    desktop,
    desktopInfo,
    windows,
    hwnd,
    shot,
    busy,
    error,
    platformSupported,
    onSelectWindow,
    onCapture,
    onNewDesktop,
    onFocusLaunch,
    onOpenActions,
    onOpenPalette,
  } = props;

  const activeWindow = windows.find((w) => w.hwnd === hwnd) ?? null;
  const capturing = busy === "screenshot";
  const loadingWindows = busy === "windows";

  // Hide untitled helper windows (Tooltip / IME / TSF) from the tab strip when
  // at least one real titled window exists; fall back to all windows otherwise.
  const titled = windows.filter((w) => w.title.trim() !== "");
  const tabWindows = titled.length > 0 ? titled : windows;

  const titleText = !desktop
    ? "未选择桌面"
    : activeWindow
      ? activeWindow.title || "（无标题窗口）"
      : loadingWindows
        ? "读取窗口中…"
        : "等待窗口";

  return (
    <section className="stage" aria-label="窗口舞台">
      <header className="stage-head">
        <div className="stage-title">
          <span className="stage-eyebrow">{desktop ? `${desktop}${desktopInfo?.attached ? " · 附着" : ""}` : "窗口预览"}</span>
          <h2 className="window-title" title={activeWindow?.title ?? undefined}>
            {titleText}
          </h2>
        </div>

        {tabWindows.length > 1 && (
          <div className="window-tabs" role="tablist" aria-label="桌面内窗口">
            {tabWindows.map((w) => (
              <button
                key={w.hwnd}
                type="button"
                role="tab"
                aria-selected={w.hwnd === hwnd}
                className={`win-tab${w.hwnd === hwnd ? " is-active" : ""}`}
                title={`${w.title || "（无标题）"} · ${hwndHex(w.hwnd)} · pid ${w.pid}`}
                onClick={() => onSelectWindow(w.hwnd)}
              >
                {shortTitle(w.title, 20)}
              </button>
            ))}
          </div>
        )}

        <div className="stage-actions">
          <button
            type="button"
            className="kbd-btn"
            onClick={onOpenPalette}
            data-action="open-palette"
            title={`命令面板（${PALETTE_HINT}）`}
            aria-label="打开命令面板"
          >
            <Search size={13} />
            <kbd>{PALETTE_HINT}</kbd>
          </button>
          <button
            type="button"
            className="btn btn-quiet btn-sm"
            onClick={() => onOpenActions("find")}
            data-action="open-actions"
            title="操作：查找与调用控件、原始输入、启动程序"
          >
            <SlidersHorizontal size={14} />
            操作
          </button>
        </div>
      </header>

      {error && (
        <div className="banner banner-err" role="alert">
          <CircleAlert size={14} />
          <span>{error}</span>
        </div>
      )}
      {!error && !platformSupported && (
        <div className="banner banner-warn" role="status">
          <CircleAlert size={14} />
          <span>{COPY.unsupportedBanner}</span>
        </div>
      )}

      <div className={`viewport${shot ? " has-shot" : ""}`} aria-live="off">
        {!desktop ? (
          <div className="empty">
            <span className="empty-icon" aria-hidden="true">
              <Monitor size={18} />
            </span>
            <h3 className="empty-title">{COPY.stageEmptyTitle}</h3>
            <p className="empty-text">{COPY.stageAgentText}</p>
            <button type="button" className="btn btn-primary" onClick={onNewDesktop} disabled={busy === "open"}>
              {busy === "open" ? <LoaderCircle size={14} className="spin" /> : <Monitor size={14} />}
              {COPY.newDesktop}
            </button>
          </div>
        ) : loadingWindows && !shot ? (
          <div className="empty">
            <LoaderCircle size={18} className="spin" />
            <p className="empty-text">正在读取桌面里的窗口…</p>
          </div>
        ) : windows.length === 0 ? (
          <div className="empty">
            <span className="empty-icon" aria-hidden="true">
              <AppWindow size={18} />
            </span>
            <h3 className="empty-title">桌面里还没有窗口</h3>
            <p className="empty-text">{COPY.stageNoWindowText}</p>
            <button type="button" className="btn" onClick={onFocusLaunch}>
              <Play size={13} />
              启动程序
            </button>
          </div>
        ) : !shot ? (
          <div className="empty">
            <span className="empty-icon" aria-hidden="true">
              <Camera size={18} />
            </span>
            <h3 className="empty-title">还没有画面</h3>
            <p className="empty-text">打开实时刷新，或手动截取当前窗口。</p>
            <button type="button" className="btn btn-primary" onClick={onCapture} disabled={!hwnd || capturing}>
              {capturing ? <LoaderCircle size={14} className="spin" /> : <Camera size={14} />}
              截屏
            </button>
          </div>
        ) : (
          <img
            className="shot-img"
            key={shot.seq}
            src={shot.url}
            alt={`桌面 ${desktop} 的窗口截图`}
            width={shot.meta.width}
            height={shot.meta.height}
            draggable={false}
          />
        )}
      </div>
    </section>
  );
}