// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// Sidebar: brand, one flat list of private desktops + harness task desktops,
// and the connection / theme controls at the bottom. Replaces TopBar + DesktopRail.

import { Download, Link2, LoaderCircle, Monitor, Moon, Plus, RefreshCw, Sun, Unplug, X } from "lucide-react";
import type { EnvInfo, DesktopInfo, StatusInfo, TaskInfo } from "../types";
import { hostPlatform, platformCopy } from "../copy";

const COPY = platformCopy(hostPlatform());
export type Theme = "light" | "dark";

interface Props {
  env: EnvInfo | null;
  status: StatusInfo | null;
  error: string | null;
  busy: string | null;
  theme: Theme;
  desktops: DesktopInfo[];
  tasks: TaskInfo[];
  selected: string | null;
  onSelect: (name: string) => void;
  onNew: () => void;
  onCloseDesktop: (name: string) => void;
  onAttachTask: (name: string) => void;
  onRefresh: () => void;
  onToggleTheme: () => void;
  onExportDiagnostics: () => void;
  exportingDiagnostics?: boolean;
}

export function Sidebar(props: Props) {
  const {
    env,
    status,
    error,
    busy,
    theme,
    desktops,
    tasks,
    selected,
    onSelect,
    onNew,
    onCloseDesktop,
    onAttachTask,
    onRefresh,
    onToggleTheme,
    onExportDiagnostics,
    exportingDiagnostics,
  } = props;

  const connected = !!status && !error;
  const version = status?.version ?? env?.appVersion ?? "";
  const creating = busy === "open";
  const attaching = busy === "attach";
  const closing = busy === "closeDesktop";
  const refreshing = busy === "status";
  const attachedNames = new Set(desktops.filter((d) => d.attached).map((d) => d.name));
  // Harness task desktops this session has not attached to yet.
  const pendingTasks = tasks.filter((t) => t.desktop && !attachedNames.has(t.desktop));

  return (
    <aside className="rail sidebar" aria-label={COPY.desktopNoun}>
      <div className="side-brand">
        <span className="brand-mark" aria-hidden="true">
          <Monitor size={15} strokeWidth={1.8} />
        </span>
        <div className="brand-text">
          <span className="brand-name">VirtualDesktopMCP</span>
          <span className="brand-sub">{version ? `监视台 · ${version}` : "监视台"}</span>
        </div>
      </div>

      <div className="side-scroll">
        <div className="side-section">
          <div className="side-head">
            <span className="side-title">桌面</span>
            <button
              type="button"
              className="icon-btn side-add"
              onClick={onNew}
              data-action="new-desktop"
              disabled={creating || closing}
              title={COPY.newDesktop}
              aria-label={COPY.newDesktop}
            >
              {creating ? <LoaderCircle size={15} className="spin" /> : <Plus size={15} />}
            </button>
          </div>

          <div className="desktop-list" role="listbox" aria-label="桌面列表">
            {desktops.length === 0 ? (
              <p className="side-empty">{COPY.noDesktops}</p>
            ) : (
              desktops.map((d) => {
                const active = d.name === selected;
                return (
                  <div
                    key={d.name}
                    role="option"
                    data-desktop={d.name}
                    data-attached={d.attached ? "true" : undefined}
                    aria-selected={active}
                    tabIndex={0}
                    className={`desktop-item${active ? " is-active" : ""}`}
                    title={d.qualified_name ?? d.name}
                    onClick={() => onSelect(d.name)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        onSelect(d.name);
                      }
                    }}
                  >
                    {d.attached ? (
                      <Link2 size={14} className="desk-icon is-attached" aria-hidden="true" />
                    ) : (
                      <Monitor size={14} className="desk-icon" aria-hidden="true" />
                    )}
                    <span className="desktop-name">{d.name}</span>
                    <button
                      type="button"
                      className="row-btn desktop-del"
                      disabled={closing}
                      title={d.attached ? `取消附着 ${d.name}（不销毁任务桌面）` : `关闭桌面 ${d.name}（结束其进程）`}
                      aria-label={d.attached ? `取消附着 ${d.name}` : `关闭桌面 ${d.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        onCloseDesktop(d.name);
                      }}
                    >
                      {d.attached ? <Unplug size={13} /> : <X size={13} />}
                    </button>
                  </div>
                );
              })
            )}
          </div>
        </div>

        {pendingTasks.length > 0 && (
          <div className="rail-tasks side-section" aria-label="Harness 任务桌面">
            <div className="side-head">
              <span className="side-title">任务桌面</span>
            </div>
            <div className="staged-list">
              {pendingTasks.map((t) => (
                <div key={t.task_id} className="task-desk-item" data-task-desktop={t.desktop} title={`${t.task_id} · ${t.state ?? "open"}`}>
                  <span className="desktop-name">{t.desktop}</span>
                  <button
                    type="button"
                    className="row-act"
                    data-action="attach-task"
                    data-desktop={t.desktop}
                    disabled={attaching || closing}
                    title={`附着任务桌面 ${t.desktop}：在主舞台预览并人工接管`}
                    aria-label={`附着 ${t.desktop}`}
                    onClick={() => t.desktop && onAttachTask(t.desktop)}
                  >
                    {attaching ? <LoaderCircle size={12} className="spin" /> : <Link2 size={12} />}
                    附着
                  </button>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>

      <div className="side-foot">
        <p className="side-note" title={COPY.isolationNote}>
          {COPY.isolationShort}
        </p>
        <div className="side-foot-row">
          <span className="side-status" role="status" aria-live="polite" title={error ?? status?.server ?? undefined}>
            <span className={`status-dot${connected ? " is-ok" : error ? " is-err" : ""}`} aria-hidden="true" />
            <span className="side-status-text">{connected ? "已连接" : error ? "未连接" : "连接中…"}</span>
          </span>
          <span className="side-tools">
            <button
              type="button"
              className="icon-btn"
              onClick={onExportDiagnostics}
              disabled={!!exportingDiagnostics}
              data-action="export-diagnostics"
              title="导出诊断包"
              aria-label="导出诊断包"
            >
              {exportingDiagnostics ? <LoaderCircle size={14} className="spin" /> : <Download size={14} />}
            </button>
            <button
              type="button"
              className="icon-btn"
              onClick={onRefresh}
              disabled={refreshing}
              data-action="refresh"
              title="刷新状态"
              aria-label="刷新状态"
            >
              {refreshing ? <LoaderCircle size={14} className="spin" /> : <RefreshCw size={14} />}
            </button>
            <button
              type="button"
              className="icon-btn"
              onClick={onToggleTheme}
              data-action="theme"
              title={theme === "dark" ? "切换到浅色" : "切换到深色"}
              aria-label={theme === "dark" ? "切换到浅色" : "切换到深色"}
            >
              {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
            </button>
          </span>
        </div>
      </div>
    </aside>
  );
}