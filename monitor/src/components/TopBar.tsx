// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover

import { LoaderCircle, Monitor, Moon, RefreshCw, Sun } from "lucide-react";
import type { EnvInfo, StatusInfo } from "../types";

export type Theme = "light" | "dark";

interface Props {
  env: EnvInfo | null;
  status: StatusInfo | null;
  error: string | null;
  busy: string | null;
  theme: Theme;
  onRefresh: () => void;
  onToggleTheme: () => void;
}

export function TopBar({ env, status, error, busy, theme, onRefresh, onToggleTheme }: Props) {
  const refreshing = busy === "status";
  const connected = !!status && !error;
  const pillClass = connected ? "is-ok" : error ? "is-err" : "";
  const pillText = connected ? "已连接 vdmcp-mcp" : error ? "未连接" : "连接中…";

  return (
    <header className="topbar">
      <div className="brand">
        <span className="brand-mark" aria-hidden="true">
          <Monitor size={16} strokeWidth={2} />
        </span>
        <div className="brand-text">
          <span className="brand-name">VirtualDesktopMCP</span>
          <span className="brand-sub">监视台 · 私有桌面控制面</span>
        </div>
      </div>

      <div className="topbar-spacer" />

      <div className="topbar-tools">
        <span className={`pill ${pillClass}`} role="status" aria-live="polite" title={error ?? status?.server ?? undefined}>
          <span className="pill-dot" aria-hidden="true" />
          {pillText}
        </span>
        <span className="version-tag num" title={env ? `Electron ${env.electron} · Chromium ${env.chrome}` : undefined}>
          {status?.version ?? env?.appVersion ?? ""}
        </span>
        <button
          type="button"
          className="icon-btn"
          onClick={onRefresh}
          disabled={refreshing}
          data-action="refresh"
          title="刷新状态"
          aria-label="刷新状态"
        >
          {refreshing ? <LoaderCircle size={16} className="spin" /> : <RefreshCw size={16} />}
        </button>
        <button
          type="button"
          className="icon-btn"
          onClick={onToggleTheme}
          data-action="theme"
          title={theme === "dark" ? "切换到浅色" : "切换到深色"}
          aria-label={theme === "dark" ? "切换到浅色" : "切换到深色"}
        >
          {theme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
        </button>
      </div>
    </header>
  );
}