// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover

import { useEffect, useState } from "react";
import {
  Check,
  CircleAlert,
  FormInput,
  Keyboard,
  LoaderCircle,
  MousePointerClick,
  Rocket,
  Search,
  Send,
  Zap,
} from "lucide-react";
import type { ActResult, EnvInfo, FindResult, StatusInfo } from "../types";

interface Props {
  desktop: string | null;
  hwnd: number | null;
  env: EnvInfo | null;
  status: StatusInfo | null;
  error: string | null;
  busy: string | null;
  find: FindResult | null;
  lastAct: ActResult | null;
  query: string;
  setQuery: (q: string) => void;
  onFind: (query: string) => void;
  onAct: (action: "invoke" | "set_value", text?: string) => void;
  onInput: (payload: { kind: "click" | "text" | "key"; x?: number; y?: number; text?: string; key?: string }) => void;
  onLaunch: (path: string, args: string) => void;
}

const KEYS: Array<[string, string]> = [
  ["enter", "Enter"],
  ["tab", "Tab"],
  ["esc", "Esc"],
  ["space", "Space"],
  ["backspace", "Backspace"],
  ["delete", "Delete"],
  ["up", "↑"],
  ["down", "↓"],
  ["left", "←"],
  ["right", "→"],
  ["home", "Home"],
  ["end", "End"],
];

export function Inspector(props: Props) {
  const {
    desktop,
    hwnd,
    env,
    status,
    error,
    busy,
    find,
    lastAct,
    query,
    setQuery,
    onFind,
    onAct,
    onInput,
    onLaunch,
  } = props;

  const [x, setX] = useState("");
  const [y, setY] = useState("");
  const [text, setText] = useState("");
  const [key, setKey] = useState("enter");
  const [value, setValue] = useState("");
  const [path, setPath] = useState("");
  const [args, setArgs] = useState("");

  const ready = !!desktop && !!hwnd;
  const finding = busy === "find";
  const acting = busy === "act";
  const inputting = busy === "input";
  const launching = busy === "launch";

  useEffect(() => {
    setValue(find?.found ? (find.found.value ?? "") : "");
  }, [find]);

  const found = find?.found ?? null;
  const canInvoke = !!found && found.enabled;
  const canSetValue = !!found && found.enabled;

  const submitFind = (e: React.FormEvent) => {
    e.preventDefault();
    const q = query.trim();
    if (!q || !ready) return;
    onFind(q);
  };

  const submitClick = (e: React.FormEvent) => {
    e.preventDefault();
    const nx = Number.parseInt(x, 10);
    const ny = Number.parseInt(y, 10);
    if (!Number.isFinite(nx) || !Number.isFinite(ny)) return;
    onInput({ kind: "click", x: nx, y: ny });
  };

  const submitText = (e: React.FormEvent) => {
    e.preventDefault();
    if (!text) return;
    onInput({ kind: "text", text });
  };

  const submitLaunch = (e: React.FormEvent) => {
    e.preventDefault();
    const p = path.trim();
    if (!p) return;
    onLaunch(p, args.trim());
  };

  return (
    <aside className="panel inspector" aria-label="操作">
      <div className="panel-head">
        <div className="panel-heading">
          <span className="micro">{desktop ? `目标 · ${desktop}` : "选择桌面后可用"}</span>
          <h2 className="panel-title">操作</h2>
        </div>
      </div>

      {error && (
        <div className="banner banner-err" role="alert">
          <CircleAlert size={14} />
          <span>{error}</span>
        </div>
      )}
      {!error && status && !status.platform_supported && (
        <div className="banner banner-warn" role="status">
          <CircleAlert size={14} />
          <span>当前系统不支持私有桌面（仅支持 Windows）。</span>
        </div>
      )}

      <div className="insp-body">
        {/* ── 查找与操作 ───────────────────────────────── */}
        <section className="section" aria-label="查找与操作">
          <div className="section-head">
            <Search size={13} />
            <span className="section-title">查找与操作</span>
          </div>

          <form className="field-row" onSubmit={submitFind}>
            <input
              className="input"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="目标描述，如 Increment"
              aria-label="目标描述"
              disabled={!ready}
              spellCheck={false}
            />
            <button type="submit" className="btn" disabled={!ready || !query.trim() || finding} data-action="find">
              {finding ? <LoaderCircle size={14} className="spin" /> : <Search size={14} />}
              查找
            </button>
          </form>

          {find && (
            <div className="result-card">
              {found ? (
                <>
                  <div className="result-top">
                    <span className="result-name" title={found.name}>
                      {found.name || "（无名称控件）"}
                    </span>
                    <span className="score-chip num" title="匹配得分">
                      {find.score}
                    </span>
                  </div>
                  <div className="result-meta">
                    {found.control_type}
                    {found.automation_id ? ` · #${found.automation_id}` : ""}
                    {found.class_name ? ` · ${found.class_name}` : ""}
                    <br />
                    ({Math.round(found.x)}, {Math.round(found.y)}) {Math.round(found.w)}×{Math.round(found.h)}
                    {found.value ? ` · 值「${found.value}」` : ""}
                  </div>
                </>
              ) : (
                <>
                  <div className="result-top">
                    <span className="result-name">未找到匹配控件</span>
                    <span className="score-chip num">0</span>
                  </div>
                  <div className="result-meta">
                    {find.candidates.length > 0 ? `候选：${find.candidates.slice(0, 4).join("、")}` : `共扫描 ${find.total} 个控件，没有相近项。`}
                  </div>
                </>
              )}
            </div>
          )}

          <div className="field-row">
            <button
              type="button"
              className="btn btn-primary"
              style={{ flex: 1 }}
              disabled={!ready || !found || !canInvoke || acting}
              onClick={() => onAct("invoke")}
              data-action="invoke"
              title="InvokePattern 调用匹配到的控件"
            >
              {acting ? <LoaderCircle size={14} className="spin" /> : <Zap size={14} />}
              调用 Invoke
            </button>
          </div>
          <form className="field-row" onSubmit={(e) => { e.preventDefault(); if (ready && found && value.length >= 0 && canSetValue) onAct("set_value", value); }}>
            <input
              className="input"
              value={value}
              onChange={(e) => setValue(e.target.value)}
              placeholder="要写入的值"
              aria-label="要写入的值"
              disabled={!found}
            />
            <button type="submit" className="btn" disabled={!ready || !found || !canSetValue || acting} data-action="set-value">
              <FormInput size={14} />
              设置值
            </button>
          </form>

          {lastAct && (
            <div className={`result-note${lastAct.changed ? " is-ok" : ""}`}>
              {lastAct.changed ? <Check size={13} /> : <CircleAlert size={13} />}
              <span>
                {lastAct.method} · {lastAct.changed ? "界面已变化" : "签名未变"}
                {lastAct.after_control?.value ? ` · 现值「${lastAct.after_control.value}」` : ""}
              </span>
            </div>
          )}
          {!lastAct && <p className="hint">先在控件列表点一行，或输入描述按回车查找。</p>}
        </section>

        {/* ── 原始输入 ───────────────────────────────── */}
        <section className="section" aria-label="原始输入">
          <div className="section-head">
            <Keyboard size={13} />
            <span className="section-title">原始输入</span>
          </div>

          <form onSubmit={submitClick}>
            <div className="grid-2" style={{ marginBottom: 6 }}>
              <input
                className="input num"
                inputMode="numeric"
                value={x}
                onChange={(e) => setX(e.target.value)}
                placeholder="x"
                aria-label="客户端 x 坐标"
                disabled={!ready}
              />
              <input
                className="input num"
                inputMode="numeric"
                value={y}
                onChange={(e) => setY(e.target.value)}
                placeholder="y"
                aria-label="客户端 y 坐标"
                disabled={!ready}
              />
            </div>
            <button type="submit" className="btn" style={{ width: "100%" }} disabled={!ready || !x || !y || inputting}>
              {inputting ? <LoaderCircle size={14} className="spin" /> : <MousePointerClick size={14} />}
              左键点击 (x, y)
            </button>
          </form>

          <form className="field-row" onSubmit={submitText}>
            <input
              className="input"
              value={text}
              onChange={(e) => setText(e.target.value)}
              placeholder="要输入的文本"
              aria-label="要输入的文本"
              disabled={!ready}
            />
            <button type="submit" className="btn" disabled={!ready || !text || inputting}>
              <Send size={14} />
              发送
            </button>
          </form>

          <div className="field-row">
            <select className="input" value={key} onChange={(e) => setKey(e.target.value)} disabled={!ready} aria-label="按键">
              {KEYS.map(([v, label]) => (
                <option key={v} value={v}>
                  {label}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="btn"
              disabled={!ready || inputting}
              onClick={() => onInput({ kind: "key", key })}
            >
              <Keyboard size={14} />
              按键
            </button>
          </div>
          <p className="hint">走 PostMessage，投递到私有桌面的窗口，不会抢占你的鼠标键盘。</p>
        </section>

        {/* ── 启动程序 ───────────────────────────────── */}
        <section className="section" aria-label="启动程序">
          <div className="section-head">
            <Rocket size={13} />
            <span className="section-title">启动程序</span>
          </div>
          <form onSubmit={submitLaunch} style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <input
              id="vdmcp-launch-path"
              className="input mono"
              value={path}
              onChange={(e) => setPath(e.target.value)}
              placeholder="exe 路径，如 C:\Windows\System32\notepad.exe"
              aria-label="程序路径"
              disabled={!desktop}
              spellCheck={false}
            />
            <input
              className="input mono"
              value={args}
              onChange={(e) => setArgs(e.target.value)}
              placeholder="参数（可选）"
              aria-label="程序参数"
              disabled={!desktop}
              spellCheck={false}
            />
            <button type="submit" className="btn" style={{ width: "100%" }} disabled={!desktop || !path.trim() || launching} data-action="launch">
              {launching ? <LoaderCircle size={14} className="spin" /> : <Rocket size={14} />}
              {desktop ? "在当前私有桌面启动" : "先新建或选择一个桌面"}
            </button>
          </form>
          <p className="hint">程序只出现在私有桌面里，等窗口就绪后自动截屏并列入舞台。</p>
        </section>
      </div>

      <div className="insp-foot">
        <span>{status ? (status.uia_supported ? "UIA 就绪" : "UIA 不可用") : "—"}</span>
        <span className="num">{env ? `${env.platform} · Electron ${env.electron}` : "—"}</span>
      </div>
    </aside>
  );
}