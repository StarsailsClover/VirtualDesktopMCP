// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// Dock: the single bottom panel — plain-text tabs (controls / activity / task)
// and a quiet right-hand toolbar (capture, scan, capture meta).

import { Camera, CircleAlert, Info, LoaderCircle, ScanSearch } from "lucide-react";
import type { ActivityItem, ActivityKind, Control, TaskTab } from "../types";
import { fmtTime } from "../api";
import { TaskPanel } from "./TaskPanel";
import { controlStateText, type ShotState } from "./WindowStage";
import { hostPlatform, platformCopy } from "../copy";

const COPY = platformCopy(hostPlatform());

interface Props {
  desktop: string | null;
  hwnd: number | null;
  shot: ShotState | null;
  controls: Control[] | null;
  tab: TaskTab;
  activity: ActivityItem[];
  pickedName: string | null;
  busy: string | null;
  /** Live refresh of the selected desktop's window list and frame. */
  live: boolean;
  onToggleLive: () => void;
  onSetTab: (tab: TaskTab) => void;
  onScan: () => void;
  onCapture: () => void;
  onPickControl: (c: Control) => void;
  onLog: (kind: ActivityKind, text: string) => void;
  onTasksChanged: () => void;
  onTaskClosed: (desktop?: string | null) => void;
}

export function Dock(props: Props) {
  const {
    desktop,
    hwnd,
    shot,
    controls,
    tab,
    activity,
    pickedName,
    busy,
    live,
    onToggleLive,
    onSetTab,
    onScan,
    onCapture,
    onPickControl,
    onLog,
    onTasksChanged,
    onTaskClosed,
  } = props;

  const capturing = busy === "screenshot";
  const scanning = busy === "scan";

  return (
    <section className="dock" aria-label="窗口详情">
      <div className="dock-head">
        <div className="dock-tabs" role="tablist" aria-label="窗口详情">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "controls"}
            className={`tab${tab === "controls" ? " is-active" : ""}`}
            onClick={() => onSetTab("controls")}
            data-action="tab-controls"
          >
            控件
            {controls && <span className="tab-num">{controls.length}</span>}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "activity"}
            className={`tab${tab === "activity" ? " is-active" : ""}`}
            onClick={() => onSetTab("activity")}
            data-action="tab-activity"
          >
            活动
            {activity.length > 0 && <span className="tab-num">{activity.length}</span>}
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
            任务
          </button>
        </div>

        <div className="dock-tools">
          <button
            type="button"
            className={`tool-toggle${live ? " is-active" : ""}`}
            onClick={onToggleLive}
            data-action="toggle-live"
            aria-pressed={live}
            title={live ? "实时刷帧已开启：自动刷新窗口列表与画面" : "实时刷帧已关闭：仅手动截屏"}
          >
            实时
          </button>
          {shot && (
            <span className="shot-meta" title="最近一次截屏">
              {shot.meta.width}×{shot.meta.height} · {fmtTime(shot.at)}
            </span>
          )}
          <button
            type="button"
            className="icon-btn"
            onClick={onCapture}
            disabled={!hwnd || capturing}
            data-action="capture"
            title="截屏"
            aria-label="截屏"
          >
            {capturing ? <LoaderCircle size={15} className="spin" /> : <Camera size={15} />}
          </button>
          <button
            type="button"
            className="icon-btn"
            onClick={onScan}
            disabled={!hwnd || scanning}
            data-action="scan"
            title={COPY.scanTitle}
            aria-label="扫描控件"
          >
            {scanning ? <LoaderCircle size={15} className="spin" /> : <ScanSearch size={15} />}
          </button>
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
                {COPY.scanEmpty}
              </div>
            ) : (
              <>
                <div className="ctl-head">
                  <span>名称</span>
                  <span>类型</span>
                  <span>Automation ID</span>
                  <span>状态</span>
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
                      <span className={`ctl-name${c.name ? "" : " is-dim"}`}>{c.name || "（无名称）"}</span>
                      <span className="ctl-type">{c.control_type}</span>
                      <span className="ctl-id mono">{c.automation_id || "—"}</span>
                      <span className="ctl-state">{st}</span>
                    </button>
                  );
                })}
              </>
            )
          ) : (
            <div className="dock-empty">
              <Info size={14} />
              {desktop && hwnd ? "还没有扫描。点击右侧的扫描按钮枚举可访问控件。" : "选择一个窗口后即可扫描控件。"}
            </div>
          )
        ) : activity.length === 0 ? (
          <div className="dock-empty">
            <Info size={14} />
            操作日志：每一次查找、调用、输入和启动都会记录在这里。
          </div>
        ) : (
          activity.map((a) => (
            <div key={a.id} className={`act-row is-${a.kind}`}>
              <span className="act-time">{fmtTime(a.at)}</span>
              <span className="act-text">
                {a.kind === "err" && <CircleAlert size={13} className="act-ico" aria-hidden="true" />}
                {a.text}
              </span>
            </div>
          ))
        )}
      </div>
    </section>
  );
}