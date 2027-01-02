// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// Command palette (Ctrl K): one search field for every action and desktop.
// Filtering is token-based (every whitespace-separated token must appear in the
// label, group, hint or keywords). ↑↓ select · Enter runs · Esc closes (App).

import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import {
  Camera,
  Download,
  History,
  Keyboard,
  Link2,
  ListTree,
  Monitor,
  Moon,
  Plus,
  RefreshCw,
  Rocket,
  ScanSearch,
  Search,
  Unplug,
  Zap,
} from "lucide-react";

export type PaletteIcon =
  | "plus"
  | "refresh"
  | "camera"
  | "scan"
  | "find"
  | "input"
  | "launch"
  | "controls"
  | "activity"
  | "task"
  | "theme"
  | "desktop"
  | "attach"
  | "detach"
  | "download";

export interface PaletteCommand {
  id: string;
  group: string;
  label: string;
  hint?: string;
  keywords?: string;
  icon: PaletteIcon;
  run: () => void;
}

interface Props {
  commands: PaletteCommand[];
  onClose: () => void;
}

const ICONS: Record<PaletteIcon, React.ReactNode> = {
  plus: <Plus size={15} />,
  refresh: <RefreshCw size={15} />,
  camera: <Camera size={15} />,
  scan: <ScanSearch size={15} />,
  find: <Zap size={15} />,
  input: <Keyboard size={15} />,
  launch: <Rocket size={15} />,
  controls: <ListTree size={15} />,
  activity: <History size={15} />,
  task: <ListTree size={15} />,
  theme: <Moon size={15} />,
  desktop: <Monitor size={15} />,
  attach: <Link2 size={15} />,
  detach: <Unplug size={15} />,
  download: <Download size={15} />,
};

export function CommandPalette({ commands, onClose }: Props) {
  const [q, setQ] = useState("");
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const filtered = useMemo(() => {
    const tokens = q.trim().toLowerCase().split(/\s+/).filter(Boolean);
    if (tokens.length === 0) return commands;
    return commands.filter((c) => {
      const hay = `${c.label} ${c.group} ${c.hint ?? ""} ${c.keywords ?? ""}`.toLowerCase();
      return tokens.every((t) => hay.includes(t));
    });
  }, [q, commands]);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    setActive(0);
  }, [q]);

  useEffect(() => {
    const el = listRef.current?.querySelector<HTMLElement>(`[data-idx="${active}"]`);
    el?.scrollIntoView({ block: "nearest" });
  }, [active, filtered.length]);

  function runAt(i: number) {
    const c = filtered[i];
    if (!c) return;
    onClose();
    c.run();
  }

  return (
    <div
      className="palette-layer"
      role="presentation"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="palette" role="dialog" aria-modal="true" aria-label="命令面板">
        <div className="palette-input">
          <Search size={16} aria-hidden="true" />
          <input
            ref={inputRef}
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder="输入命令或桌面名…"
            aria-label="搜索命令"
            spellCheck={false}
            autoComplete="off"
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setActive((a) => (filtered.length === 0 ? 0 : Math.min(a + 1, filtered.length - 1)));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setActive((a) => Math.max(a - 1, 0));
              } else if (e.key === "Enter") {
                e.preventDefault();
                runAt(active);
              }
            }}
          />
          <kbd>Esc</kbd>
        </div>

        <div className="palette-list" ref={listRef} role="listbox" aria-label="命令">
          {filtered.length === 0 ? (
            <div className="palette-empty">没有匹配的命令</div>
          ) : (
            filtered.map((c, i) => {
              const showGroup = i === 0 || filtered[i - 1].group !== c.group;
              return (
                <Fragment key={c.id}>
                  {showGroup && <div className="palette-group">{c.group}</div>}
                  <button
                    type="button"
                    role="option"
                    aria-selected={i === active}
                    data-idx={i}
                    data-cmd={c.id}
                    className={`palette-item${i === active ? " is-active" : ""}`}
                    onMouseDown={(e) => e.preventDefault()}
                    onMouseMove={() => {
                      if (i !== active) setActive(i);
                    }}
                    onClick={() => runAt(i)}
                  >
                    <span className="palette-ico" aria-hidden="true">
                      {ICONS[c.icon]}
                    </span>
                    <span className="palette-label">{c.label}</span>
                    {c.hint && <span className="palette-hint">{c.hint}</span>}
                  </button>
                </Fragment>
              );
            })
          )}
        </div>

        <div className="palette-foot">
          <span>
            <kbd>↑</kbd>
            <kbd>↓</kbd> 选择
          </span>
          <span>
            <kbd>↵</kbd> 执行
          </span>
          <span>
            <kbd>Esc</kbd> 关闭
          </span>
        </div>
      </div>
    </div>
  );
}