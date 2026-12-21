// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover

import { AppWindow, Cpu, Info, LoaderCircle, Plus, Trash2 } from "lucide-react";
import type { DesktopInfo } from "../types";

interface Props {
  desktops: DesktopInfo[];
  selected: string | null;
  busy: string | null;
  onSelect: (name: string) => void;
  onNew: () => void;
  onCloseDesktop: (name: string) => void;
}

export function DesktopRail({ desktops, selected, busy, onSelect, onNew, onCloseDesktop }: Props) {
  const creating = busy === "open";
  const closing = busy === "closeDesktop";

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
                  <span className="desktop-name mono">{d.name}</span>
                  <span className="desktop-meta num">
                    <span title="窗口数">
                      <AppWindow size={11} />
                      {windows} 窗口
                    </span>
                    <span title="进程数">
                      <Cpu size={11} />
                      {pids}
                    </span>
                  </span>
                </div>
                <button
                  type="button"
                  className="icon-btn desktop-del btn-quiet-danger"
                  disabled={closing}
                  title={`关闭桌面 ${d.name}（结束其进程）`}
                  aria-label={`关闭桌面 ${d.name}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    onCloseDesktop(d.name);
                  }}
                >
                  <Trash2 size={14} />
                </button>
              </div>
            );
          })
        )}
      </div>

      <div className="rail-note">
        <Info size={13} aria-hidden="true" />
        <span>只隔离窗口的输入与可见性，不是安全沙箱；不会占用你主桌面的鼠标和键盘。</span>
      </div>
    </aside>
  );
}