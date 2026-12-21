// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover

import { AppWindow, Cpu, Info, LoaderCircle, Plug, Plus, Trash2, Unplug } from "lucide-react";
import type { DesktopInfo, TaskInfo } from "../types";

interface Props {
  desktops: DesktopInfo[];
  tasks: TaskInfo[];
  selected: string | null;
  busy: string | null;
  onSelect: (name: string) => void;
  onNew: () => void;
  onCloseDesktop: (name: string) => void;
  onAttachTask: (name: string) => void;
}

export function DesktopRail({ desktops, tasks, selected, busy, onSelect, onNew, onCloseDesktop, onAttachTask }: Props) {
  const creating = busy === "open";
  const attaching = busy === "attach";
  const closing = busy === "closeDesktop";
  const attachedNames = new Set(desktops.filter((d) => d.attached).map((d) => d.name));
  // Harness task desktops this session has not attached to yet.
  const pendingTasks = tasks.filter((t) => t.desktop && !attachedNames.has(t.desktop));

  return (
    <aside className="panel rail" aria-label="私有桌面">
      <div className="panel-head">
        <div className="panel-heading">
          <span className="micro num">{desktops.length} 个桌面</span>
          <h2 className="panel-title">私有桌面</h2>
        </div>
        <button
          type="button"
          className="btn btn-sm"
          onClick={onNew}
          data-action="new-desktop"
          disabled={creating || closing}
          title="在内置 Windows 桌面上新建一个私有桌面"
        >
          {creating ? <LoaderCircle size={13} className="spin" /> : <Plus size={14} />}
          新建
        </button>
      </div>

      <div className="desktop-list" role="listbox" aria-label="桌面列表">
        {desktops.length === 0 ? (
          <p className="hint" style={{ padding: "8px 6px" }}>
            还没有私有桌面。点击「新建」让 Agent 拥有一个不打扰你的工作台。
          </p>
        ) : (
          desktops.map((d) => {
            const active = d.name === selected;
            const windows = d.windows ?? 0;
            const pids = d.pids?.length ?? 0;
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
                <div className="desktop-item-main">
                  <span className="desktop-line">
                    <span className="desktop-name mono">{d.name}</span>
                    {d.attached && <span className="desk-tag">附着</span>}
                  </span>
                  <span className="desktop-meta num">
                    <span title="窗口数">
                      <AppWindow size={11} />
                      {windows} 窗口
                    </span>
                    <span title={d.attached ? "任务桌面由创建它的 Harness 会话管理进程" : "本会话启动的进程数"}>
                      <Cpu size={11} />
                      {d.attached ? "Harness" : pids}
                    </span>
                  </span>
                </div>
                <button
                  type="button"
                  className={`icon-btn desktop-del${d.attached ? "" : " btn-quiet-danger"}`}
                  disabled={closing}
                  title={d.attached ? `取消附着 ${d.name}（不销毁任务桌面）` : `关闭桌面 ${d.name}（结束其进程）`}
                  aria-label={d.attached ? `取消附着 ${d.name}` : `关闭桌面 ${d.name}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    onCloseDesktop(d.name);
                  }}
                >
                  {d.attached ? <Unplug size={14} /> : <Trash2 size={14} />}
                </button>
              </div>
            );
          })
        )}
      </div>

      {pendingTasks.length > 0 && (
        <div className="rail-tasks" aria-label="Harness 任务桌面">
          <div className="rail-subhead">
            <span className="micro">任务桌面 · Harness</span>
            <span className="micro num">{pendingTasks.length}</span>
          </div>
          <div className="staged-list">
            {pendingTasks.map((t) => (
              <div key={t.task_id} className="task-desk-item" data-task-desktop={t.desktop}>
                <div className="task-desk-main">
                  <span className="desktop-name mono">{t.desktop}</span>
                  <span className="desktop-meta num">
                    {t.task_id} · {t.state ?? "open"}
                  </span>
                </div>
                <button
                  type="button"
                  className="btn btn-sm"
                  data-action="attach-task"
                  data-desktop={t.desktop}
                  disabled={attaching || closing}
                  title={`附着任务桌面 ${t.desktop}：在主舞台预览并人工接管`}
                  onClick={() => t.desktop && onAttachTask(t.desktop)}
                >
                  {attaching ? <LoaderCircle size={13} className="spin" /> : <Plug size={13} />}
                  附着
                </button>
              </div>
            ))}
          </div>
        </div>
      )}

      <div className="rail-note">
        <Info size={13} aria-hidden="true" />
        <span>只隔离窗口的输入与可见性，不是安全沙箱；不会占用你主桌面的鼠标和键盘。</span>
      </div>
    </aside>
  );
}