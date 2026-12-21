// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover

import {
  AppWindow,
  Camera,
  Check,
  CircleAlert,
  History,
  Info,
  ListChecks,
  ListTree,
  LoaderCircle,
  Monitor,
  Play,
  RefreshCw,
  ScanSearch,
} from "lucide-react";
import type { ActivityItem, ActivityKind, Control, ShotMeta, TaskTab, WindowInfo } from "../types";
import { fmtTime, hwndHex, shortTitle } from "../api";
import { TaskPanel } from "./TaskPanel";

export interface ShotState {
  url: string;
  meta: ShotMeta;
  at: number;
  seq: number;
}

interface Props {
  desktop: string | null;
  windows: WindowInfo[];
  hwnd: number | null;
  shot: ShotState | null;
  controls: Control[] | null;
  tab: TaskTab;
  activity: ActivityItem[];
  pickedName: string | null;
  busy: string | null;
  onSelectWindow: (hwnd: number) => void;
  onPickControl: (c: Control) => void;
  onCapture: () => void;
  onScan: () => void;
  onNewDesktop: () => void;
  onFocusLaunch: () => void;
  onSetTab: (tab: TaskTab) => void;
  onLog: (kind: ActivityKind, text: string) => void;
  onTasksChanged: () => void;
  onTaskClosed: (desktop?: string | null) => void;
}

function controlStateText(c: Control): { text: string; dot: string } {
  if (c.toggleable && c.toggle_state) {
    const map: Record<string, string> = { on: "已开启", off: "已关闭", indeterminate: "不确定" };
    return { text: map[c.toggle_state] ?? c.toggle_state, dot: c.toggle_state === "on" ? "is-on" : "" };
  }
  if (!c.enabled) return { text: "已禁用", dot: "" };
  if (c.invokable) return { text: "可调用", dot: "is-on" };
  if (c.value) return { text: "有内容", dot: "is-warn" };
  return { text: "—", dot: "" };
}

export function WindowStage(props: Props) {
  const {
    desktop,
    windows,
    hwnd,
    shot,
    controls,
    tab,
    activity,
    pickedName,
    busy,
    onSelectWindow,
    onPickControl,
    onCapture,
    onScan,
    onNewDesktop,
    onFocusLaunch,
    onSetTab,
    onLog,
    onTasksChanged,
    onTaskClosed,
  } = props;

  const activeWindow = windows.find((w) => w.hwnd === hwnd) ?? null;
  const capturing = busy === "screenshot";
  const scanning = busy === "scan";
  const loadingWindows = busy === "windows";

  const titleText = !desktop
    ? "未选择桌面"
    : activeWindow
      ? activeWindow.title || "（无标题窗口）"
      : "等待窗口";

  const colours = shot?.meta.distinct_colours ?? shot?.meta.colours;

  return (
    <section className="panel stage" aria-label="窗口舞台">
      <div className="stage-head">
        <div className="stage-title">
          <span className="micro">{desktop ? `私有桌面 · ${desktop}` : "窗口预览"}</span>
          <h2 className="window-title" title={activeWindow?.title ?? undefined}>
            {titleText}
          </h2>
        </div>
        {windows.length > 0 && (
          <div className="window-tabs" role="tablist" aria-label="桌面内窗口">
            {windows.map((w) => (
              <button
                key={w.hwnd}
                type="button"
                role="tab"
                aria-selected={w.hwnd === hwnd}
                className={`win-chip${w.hwnd === hwnd ? " is-active" : ""}`}
                title={`${w.title || "（无标题）"} · ${hwndHex(w.hwnd)} · pid ${w.pid}`}
                onClick={() => onSelectWindow(w.hwnd)}
              >
                {shortTitle(w.title, 18)}
              </button>
            ))}
          </div>
        )}
      </div>

      <div className="stage-body">
        <div className={`viewport${desktop && windows.length > 0 && shot ? " has-shot" : ""}`} aria-live="off">
          {!desktop ? (
            <div className="empty">
              <span className="empty-icon" aria-hidden="true">
                <Monitor size={20} />
              </span>
              <h3 className="empty-title">还没有私有桌面</h3>
              <p className="empty-text">
                新建一个独立于主桌面的 Windows 桌面，让 Agent 在其中启动程序、扫描控件并操作窗口。
              </p>
              <button type="button" className="btn btn-primary" onClick={onNewDesktop} disabled={busy === "open"}>
                {busy === "open" ? <LoaderCircle size={14} className="spin" /> : <Monitor size={14} />}
                新建私有桌面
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
                <AppWindow size={20} />
              </span>
              <h3 className="empty-title">桌面里还没有窗口</h3>
              <p className="empty-text">在右侧「启动程序」填入一个 exe 路径和参数，它会在当前私有桌面里运行，不会弹到你的屏幕上。</p>
              <button type="button" className="btn" onClick={onFocusLaunch}>
                <Play size={13} />
                去启动程序
              </button>
            </div>
          ) : !shot ? (
            <div className="empty">
              <span className="empty-icon" aria-hidden="true">
                <Camera size={20} />
              </span>
              <h3 className="empty-title">还没有画面</h3>
              <p className="empty-text">点一下「截屏」，捕获这个窗口的当前画面。</p>
              <button type="button" className="btn btn-primary" onClick={onCapture} disabled={!hwnd || capturing}>
                {capturing ? <LoaderCircle size={14} className="spin" /> : <Camera size={14} />}
                截屏
              </button>
            </div>
          ) : (
            <>
              <div className="viewport-overlay">
                <span className="shot-badge num">
                  {shot.meta.width}×{shot.meta.height}
                  {colours !== undefined ? ` · ${colours} 色` : ""} · {fmtTime(shot.at)}
                </span>
                <div className="viewport-actions">
                  <button
                    type="button"
                    className="icon-btn"
                    onClick={onCapture}
                    disabled={!hwnd || capturing}
                    data-action="capture"
                    title="重新截屏"
                    aria-label="重新截屏"
                  >
                    {capturing ? <LoaderCircle size={15} className="spin" /> : <Camera size={15} />}
                  </button>
                  <button
                    type="button"
                    className="icon-btn"
                    onClick={onScan}
                    disabled={!hwnd || scanning}
                    data-action="scan"
                    title="扫描控件（UIA）"
                    aria-label="扫描控件"
                  >
                    {scanning ? <LoaderCircle size={15} className="spin" /> : <ScanSearch size={15} />}
                  </button>
                </div>
              </div>
              <img className="shot-img" key={shot.seq} src={shot.url} alt={`桌面 ${desktop} 的窗口截图`} draggable={false} />
            </>
          )}
        </div>

        <div className="dock">
          <div className="dock-tabs" role="tablist" aria-label="窗口详情">
            <button
              type="button"
              role="tab"
              aria-selected={tab === "controls"}
              className={`tab${tab === "controls" ? " is-active" : ""}`}
              onClick={() => onSetTab("controls")}
              data-action="tab-controls"
            >
              <ListTree size={14} />
              控件
              <span className="tab-count num">{controls ? controls.length : "—"}</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === "activity"}
              className={`tab${tab === "activity" ? " is-active" : ""}`}
              onClick={() => onSetTab("activity")}
              data-action="tab-activity"
            >
              <History size={14} />
              活动
              <span className="tab-count num">{activity.length}</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === "task"}
              className={`tab${tab === "task" ? " is-active" : ""}`}
              onClick={() => onSetTab("task")}
              data-action="tab-task"
              title="任务台：由内嵌 Harness 执行 vd_task_* 计划"
            >
              <ListChecks size={14} />
              任务
            </button>
            <div className="dock-tools">
              {tab === "controls" && (
                <button
                  type="button"
                  className="btn btn-sm btn-ghost"
                  onClick={onScan}
                  disabled={!hwnd || scanning}
                  data-action="scan"
                  title="通过 UI Automation 扫描该窗口的控件"
                >
                  {scanning ? <LoaderCircle size={13} className="spin" /> : <RefreshCw size={13} />}
                  扫描
                </button>
              )}
            </div>
          </div>

          <div className="dock-body">
            {tab === "task" ? (
              <TaskPanel onLog={onLog} onTasksChanged={onTasksChanged} onTaskClosed={onTaskClosed} />
            ) : tab === "controls" ? (
              controls ? (
                controls.length === 0 ? (
                  <div className="dock-empty">
                    <Info size={14} />
                    这个窗口没有可访问的 UIA 控件。
                  </div>
                ) : (
                  <>
                    <div className="ctl-head">
                      <span>类型</span>
                      <span>名称</span>
                      <span>Automation ID</span>
                      <span style={{ textAlign: "right" }}>状态</span>
                    </div>
                    {controls.map((c, i) => {
                      const st = controlStateText(c);
                      const picked = pickedName !== null && c.name === pickedName;
                      return (
                        <button
                          key={`${c.name}-${c.automation_id}-${i}`}
                          type="button"
                          className={`ctl-row${picked ? " is-picked" : ""}`}
                          title={`${c.control_type} · ${c.name || "（无名称）"} @ (${Math.round(c.x)}, ${Math.round(c.y)}) ${Math.round(c.w)}×${Math.round(c.h)}`}
                          onClick={() => onPickControl(c)}
                        >
                          <span className="ctl-type">{c.control_type}</span>
                          <span className={`ctl-name${c.name ? "" : " is-dim"}`}>{c.name || "（无名称）"}</span>
                          <span className="ctl-id mono">{c.automation_id || "—"}</span>
                          <span className="ctl-state">
                            <span className={`state-dot ${st.dot}`} aria-hidden="true" />
                            {st.text}
                          </span>
                        </button>
                      );
                    })}
                  </>
                )
              ) : (
                <div className="dock-empty">
                  <Info size={14} />
                  {desktop && hwnd ? "尚未扫描。点击右上角「扫描」枚举可访问控件。" : "选择一个窗口后即可扫描控件。"}
                </div>
              )
            ) : activity.length === 0 ? (
              <div className="dock-empty">
                <Info size={14} />
                这里是操作日志：每一次查找、调用、输入和启动都会记录在此。
              </div>
            ) : (
              activity.map((a) => (
                <div key={a.id} className={`act-row is-${a.kind}`}>
                  <span className="act-time num">{fmtTime(a.at)}</span>
                  <span className={`act-glyph is-${a.kind}`} aria-hidden="true">
                    {a.kind === "ok" ? (
                      <Check size={13} />
                    ) : a.kind === "err" ? (
                      <CircleAlert size={13} />
                    ) : (
                      <Info size={13} />
                    )}
                  </span>
                  <span className="act-text">{a.text}</span>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </section>
  );
}