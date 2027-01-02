// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// App shell (Alpha 8): owns all state, renders the studio layout —
// Sidebar · Stage · Dock · Actions drawer · Command palette.

import { useEffect, useRef, useState } from "react";
import { callOp, callTask, errText, exportDiagnostics, getEnv } from "./api";
import type {
  ActResult,
  ActivityItem,
  ActivityKind,
  Control,
  DesktopInfo,
  EnvInfo,
  FindResult,
  LaunchResult,
  ScanResult,
  ShotMeta,
  StatusInfo,
  TaskInfo,
  TaskTab,
  WindowInfo,
} from "./types";
import { Sidebar, type Theme } from "./components/Sidebar";
import { WindowStage, type ActionSection, type ShotState } from "./components/WindowStage";
import { Dock } from "./components/Dock";
import { Inspector, type ActionsFocus } from "./components/Inspector";
import { CommandPalette, type PaletteCommand } from "./components/CommandPalette";
import { getTaskSnapshot } from "./components/TaskPanel";
import { hostPlatform, platformCopy } from "./copy";
import "./styles/tokens.css";
import "./styles/app.css";

const THEME_KEY = "vdmcp-monitor-theme";
const LIVE_KEY = "vdmcp-monitor-live";
/** Alpha 10 live refresh: how often the stage quietly re-polls windows + frame. */
const LIVE_INTERVAL_MS = 1200;
const COPY = platformCopy(hostPlatform());

function initialLive(): boolean {
  try {
    const saved = localStorage.getItem(LIVE_KEY);
    if (saved === "0") return false;
    if (saved === "1") return true;
  } catch {
    /* ignore */
  }
  return true;
}

function initialTheme(): Theme {
  try {
    const saved = localStorage.getItem(THEME_KEY);
    if (saved === "light" || saved === "dark") return saved;
  } catch {
    /* ignore */
  }
  return typeof matchMedia === "function" && matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

/** Largest window first: the main app window leads the tabs and is auto-selected. */
function stageOrder(list: WindowInfo[]): WindowInfo[] {
  const area = (w: WindowInfo) => Math.max(0, w.rect.right - w.rect.left) * Math.max(0, w.rect.bottom - w.rect.top);
  return [...list].sort((a, b) => area(b) - area(a));
}

/** Split an argv string, honouring double quotes. */
function parseArgv(input: string): string[] {
  const out: string[] = [];
  let cur = "";
  let quoted = false;
  let has = false;
  for (const ch of input) {
    if (ch === '"') {
      quoted = !quoted;
      has = true;
    } else if (!quoted && /\s/.test(ch)) {
      if (has) {
        out.push(cur);
        cur = "";
        has = false;
      }
    } else {
      cur += ch;
      has = true;
    }
  }
  if (has) out.push(cur);
  return out;
}

export default function App() {
  const [env, setEnv] = useState<EnvInfo | null>(null);
  const [status, setStatus] = useState<StatusInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const [desktop, setDesktop] = useState<string | null>(null);
  const [tasks, setTasks] = useState<TaskInfo[]>([]);
  const [windows, setWindows] = useState<WindowInfo[]>([]);
  const [hwnd, setHwnd] = useState<number | null>(null);
  const [shot, setShot] = useState<ShotState | null>(null);
  const [controls, setControls] = useState<Control[] | null>(null);
  const [tab, setTab] = useState<TaskTab>("controls");
  const [activity, setActivity] = useState<ActivityItem[]>([]);
  const [find, setFind] = useState<FindResult | null>(null);
  const [lastAct, setLastAct] = useState<ActResult | null>(null);
  const [query, setQuery] = useState("");
  const [theme, setTheme] = useState<Theme>(initialTheme);
  // Live refresh (Alpha 10): on by default, persisted, pausable from the dock.
  const [live, setLive] = useState<boolean>(initialLive);

  // On-demand layers: the actions drawer (find / input / launch) and the palette.
  const [actionsOpen, setActionsOpen] = useState(false);
  const [actionsFocus, setActionsFocus] = useState<ActionsFocus | null>(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  // Alpha 29: diagnostics bundle export (sidebar button + palette command).
  const [diagBusy, setDiagBusy] = useState(false);
  const [diagPath, setDiagPath] = useState<string | null>(null);
  const paletteReturn = useRef<HTMLElement | null>(null);
  const openPalette = () => {
    const active = document.activeElement;
    paletteReturn.current = active instanceof HTMLElement && active !== document.body ? active : null;
    setPaletteOpen(true);
  };
  const closePalette = () => {
    setPaletteOpen(false);
    const prev = paletteReturn.current;
    paletteReturn.current = null;
    if (prev) requestAnimationFrame(() => { if (prev.isConnected) prev.focus(); });
  };

  const logId = useRef(0);
  const shotSeq = useRef(0);
  const focusTick = useRef(0);
  // Latest values for the live-refresh loop (it must not re-subscribe per state change).
  const liveState = useRef({ busy, desktop, hwnd, live });
  liveState.current = { busy, desktop, hwnd, live };
  const pollBusy = useRef(false);

  function toggleLive() {
    setLive((v) => {
      const next = !v;
      try {
        localStorage.setItem(LIVE_KEY, next ? "1" : "0");
      } catch {
        /* ignore */
      }
      return next;
    });
  }

  function pushLog(kind: ActivityKind, text: string) {
    const item: ActivityItem = { id: ++logId.current, kind, text, at: Date.now() };
    setActivity((prev) => [item, ...prev].slice(0, 120));
  }

  function applyTheme(next: Theme) {
    setTheme(next);
    document.documentElement.dataset.theme = next;
    try {
      localStorage.setItem(THEME_KEY, next);
    } catch {
      /* ignore */
    }
  }

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  function openActions(section: ActionSection) {
    setActionsOpen(true);
    setActionsFocus({ section, at: ++focusTick.current });
  }

  // Global keys: Ctrl/⌘ K toggles the palette; Esc closes the top layer.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        if (paletteOpen) closePalette();
        else openPalette();
        return;
      }
      if (e.key === "Escape") {
        if (paletteOpen) {
          e.preventDefault();
          closePalette();
        } else if (actionsOpen) {
          e.preventDefault();
          setActionsOpen(false);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [paletteOpen, actionsOpen]);

  /** Harness-owned task desktops (`vd_task_status` without id → `{ tasks }`). */
  async function refreshTasks(): Promise<TaskInfo[]> {
    const r = await callTask<{ ok?: boolean; tasks?: TaskInfo[] }>("status", {});
    if (r.ok && r.data && Array.isArray(r.data.tasks)) {
      setTasks(r.data.tasks);
      return r.data.tasks;
    }
    return [];
  }

  async function refreshStatusOnly(): Promise<StatusInfo | null> {
    const r = await callOp<StatusInfo>("status");
    if (r.ok && r.data) {
      setStatus(r.data);
      setError(null);
      return r.data;
    }
    return null;
  }

  async function capture(h: number, quiet = false, holdBusy = false) {
    if (!holdBusy) setBusy("screenshot");
    const r = await callOp<ShotMeta>("screenshot", { window: h });
    if (!holdBusy) setBusy(null);
    if (r.ok && r.image && r.data) {
      setShot({ url: r.image, meta: r.data, at: Date.now(), seq: ++shotSeq.current });
      if (!quiet) pushLog("ok", `截屏 ${r.data.width}×${r.data.height}（${r.data.bytes} 字节）`);
    } else {
      pushLog("err", `截屏失败：${errText(r)}`);
    }
  }

  async function selectWindow(h: number) {
    setHwnd(h);
    setShot(null);
    setControls(null);
    setFind(null);
    setLastAct(null);
    setQuery("");
    await capture(h);
  }

  async function selectDesktop(name: string) {
    setDesktop(name);
    setWindows([]);
    setHwnd(null);
    setShot(null);
    setControls(null);
    setFind(null);
    setLastAct(null);
    setQuery("");
    setBusy("windows");
    const r = await callOp<{ windows: WindowInfo[] }>("windows", { desktop: name });
    if (!r.ok || !r.data) {
      setBusy(null);
      pushLog("err", `读取窗口失败：${errText(r)}`);
      return;
    }
    const list = stageOrder(r.data.windows ?? []);
    setWindows(list);
    setBusy(null);
    if (list.length > 0) await selectWindow(list[0].hwnd);
  }

  // Initial connect: env → status → auto-select first desktop.
  useEffect(() => {
    let alive = true;
    void (async () => {
      const e = await getEnv();
      if (alive) setEnv(e);
      setBusy("status");
      const r = await callOp<StatusInfo>("status");
      if (!alive) return;
      setBusy(null);
      if (!r.ok || !r.data) {
        setStatus(null);
        setError(errText(r));
        pushLog("err", `连接 vdmcp-mcp 失败：${errText(r)}`);
        return;
      }
      setStatus(r.data);
      setError(null);
      void refreshTasks();
      const first: DesktopInfo | undefined = r.data.desktops[0];
      if (first) await selectDesktop(first.name);
    })();
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function handleRefresh() {
    setBusy("status");
    void refreshTasks();
    const r = await callOp<StatusInfo>("status");
    if (!r.ok || !r.data) {
      setBusy(null);
      setStatus(null);
      setError(errText(r));
      pushLog("err", `连接 vdmcp-mcp 失败：${errText(r)}`);
      return;
    }
    const st = r.data;
    setStatus(st);
    setError(null);
    const list = st.desktops;

    if (!desktop || !list.some((d) => d.name === desktop)) {
      setBusy(null);
      if (list.length > 0) {
        await selectDesktop(list[0].name);
        pushLog("info", "状态已刷新");
      } else {
        setDesktop(null);
        setWindows([]);
        setHwnd(null);
        setShot(null);
        setControls(null);
        setFind(null);
        setLastAct(null);
        pushLog("info", `状态已刷新，当前没有${COPY.desktopNoun}`);
      }
      return;
    }

    const w = await callOp<{ windows: WindowInfo[] }>("windows", { desktop });
    setBusy(null);
    if (!w.ok || !w.data) {
      pushLog("err", `读取窗口失败：${errText(w)}`);
      return;
    }
    const ws = stageOrder(w.data.windows ?? []);
    setWindows(ws);
    if (ws.length === 0) {
      setHwnd(null);
      setShot(null);
      setControls(null);
      pushLog("info", "状态已刷新，桌面里没有窗口");
      return;
    }
    if (hwnd != null && ws.some((x) => x.hwnd === hwnd)) {
      await capture(hwnd, true);
    } else {
      await selectWindow(ws[0].hwnd);
    }
    pushLog("info", "状态已刷新");
  }

  /** Alpha 29: collect a sanitized-on-the-main-side UI snapshot and export a diagnostics bundle. */
  async function handleExportDiagnostics() {
    if (diagBusy) return;
    setDiagBusy(true);
    const snapshot = {
      app: {
        version: env?.appVersion ?? status?.version ?? null,
        theme,
        live,
        tab,
        actions_open: actionsOpen,
        palette_open: paletteOpen,
      },
      selected_desktop: desktop,
      env,
      status,
      windows: windows.map((w) => ({ hwnd: w.hwnd, pid: w.pid, title: w.title, rect: w.rect, visible: w.visible })),
      tasks,
      activity: activity.slice(0, 60),
    };
    const r = await exportDiagnostics(snapshot);
    setDiagBusy(false);
    if (!r.ok || !r.path) {
      pushLog("err", `导出诊断包失败：${r.error ?? "未知错误"}`);
      return;
    }
    setDiagPath(r.path);
    pushLog("ok", `诊断包已导出：${r.path}`);
  }

  async function handleNewDesktop() {
    setBusy("open");
    const r = await callOp<{ ok: boolean; desktop: string; qualified_name?: string }>("open", {});
    setBusy(null);
    if (!r.ok || !r.data) {
      pushLog("err", `新建桌面失败：${errText(r)}`);
      return;
    }
    pushLog("ok", `已创建${COPY.desktopNoun} ${r.data.desktop}`);
    await refreshStatusOnly();
    await selectDesktop(r.data.desktop);
  }

  async function handleCloseDesktop(name: string) {
    setBusy("closeDesktop");
    const r = await callOp("closeDesktop", { desktop: name });
    setBusy(null);
    if (!r.ok) {
      pushLog("err", `关闭桌面失败：${errText(r)}`);
      return;
    }
    pushLog("ok", `已关闭桌面 ${name}`);
    const st = await refreshStatusOnly();
    const list = st?.desktops ?? [];
    if (desktop === name) {
      setDesktop(null);
      setWindows([]);
      setHwnd(null);
      setShot(null);
      setControls(null);
      setFind(null);
      setLastAct(null);
      setQuery("");
      if (list.length > 0) await selectDesktop(list[0].name);
    }
  }

  /** Attach to a harness task desktop (owned by another session) and show it on the stage. */
  async function handleAttachTask(name: string) {
    if (busy) return;
    setBusy("attach");
    const r = await callOp<{ ok: boolean; desktop: string; windows?: number; attached?: boolean }>("attach", { desktop: name });
    setBusy(null);
    if (!r.ok || !r.data) {
      pushLog("err", `附着任务桌面失败：${errText(r)}`);
      return;
    }
    pushLog("ok", `已附着任务桌面 ${name}（${r.data.windows ?? 0} 个窗口），可在主舞台预览并接管`);
    setTab("controls");
    await refreshStatusOnly();
    await selectDesktop(name);
  }

  /** A harness task was closed: if we were attached to its desktop, detach first. */
  async function handleTaskClosed(desktopName?: string | null) {
    if (desktopName) {
      const st = await refreshStatusOnly();
      const entry = st?.desktops.find((d) => d.name === desktopName);
      if (entry?.attached) {
        const r = await callOp<{ ok: boolean; detached?: boolean }>("closeDesktop", { desktop: desktopName });
        if (r.ok) pushLog("info", `任务已关闭，已从 ${desktopName} 解除附着`);
        const st2 = await refreshStatusOnly();
        if (desktop === desktopName) {
          setDesktop(null);
          setWindows([]);
          setHwnd(null);
          setShot(null);
          setControls(null);
          setFind(null);
          setLastAct(null);
          setQuery("");
          const next = st2?.desktops[0];
          if (next) await selectDesktop(next.name);
        }
      }
    }
    await refreshTasks();
  }

  async function handleScan() {
    if (hwnd == null) return;
    setBusy("scan");
    const r = await callOp<ScanResult>("scan", { window: hwnd });
    setBusy(null);
    if (!r.ok || !r.data) {
      pushLog("err", `扫描失败：${errText(r)}`);
      return;
    }
    setControls(r.data.controls ?? []);
    setTab("controls");
    pushLog("ok", `扫描到 ${r.data.count} 个控件`);
  }

  function handlePickControl(c: Control) {
    setQuery(c.name || c.control_type);
    setTab("controls");
    openActions("find");
  }

  async function handleFind(q: string) {
    if (hwnd == null) return;
    setBusy("find");
    const r = await callOp<FindResult>("find", { window: hwnd, query: q });
    setBusy(null);
    if (!r.ok || !r.data) {
      pushLog("err", `查找失败：${errText(r)}`);
      return;
    }
    setFind(r.data);
    if (r.data.found) {
      pushLog("ok", `匹配到「${r.data.found.name || r.data.found.control_type}」· 得分 ${r.data.score}`);
    } else {
      pushLog("info", `没有匹配「${q}」的控件（共 ${r.data.total} 个）`);
    }
  }

  async function handleAct(action: "invoke" | "set_value", text?: string) {
    if (hwnd == null) return;
    const q = query.trim();
    if (!q) return;
    setBusy("act");
    const args: Record<string, unknown> = { window: hwnd, query: q, action };
    if (action === "set_value") args.text = text ?? "";
    const r = await callOp<ActResult>("act", args);
    if (!r.ok || !r.data) {
      setBusy(null);
      pushLog("err", `${action === "invoke" ? "调用" : "设置值"}失败：${errText(r)}`);
      return;
    }
    const a = r.data;
    setLastAct(a);
    pushLog(
      "ok",
      `${a.method}「${a.control.name || a.control.control_type}」· ${a.changed ? "界面已变化" : "签名未变"}`,
    );
    // Keep `busy` set through the post-action rescan + capture so the live
    // refresh loop cannot race the composite action halfway.
    const s = await callOp<ScanResult>("scan", { window: hwnd });
    if (s.ok && s.data) setControls(s.data.controls ?? []);
    await capture(hwnd, true, true);
    await refreshStatusOnly();
    setBusy(null);
  }

  async function handleInput(payload: {
    kind: "click" | "text" | "key";
    x?: number;
    y?: number;
    text?: string;
    key?: string;
  }) {
    if (hwnd == null) return;
    setBusy("input");
    const r = await callOp("input", { window: hwnd, ...payload });
    if (!r.ok) {
      setBusy(null);
      pushLog("err", `输入失败：${errText(r)}`);
      return;
    }
    const label =
      payload.kind === "click"
        ? `点击 (${payload.x}, ${payload.y})`
        : payload.kind === "text"
          ? `输入文本「${payload.text}」`
          : `按键 ${payload.key}`;
    pushLog("ok", `${label} 已投递`);
    await capture(hwnd, true, true);
    setBusy(null);
  }

  async function handleLaunch(path: string, argsStr: string) {
    if (!desktop) return;
    setBusy("launch");
    const req: Record<string, unknown> = { desktop, path, timeout_ms: 15000 };
    const argv = parseArgv(argsStr);
    if (argv.length > 0) req.args = argv;
    const r = await callOp<LaunchResult>("launch", req);
    setBusy(null);
    if (!r.ok || !r.data) {
      pushLog("err", `启动失败：${errText(r)}`);
      return;
    }
    const res = r.data;
    pushLog(
      res.window ? "ok" : "info",
      res.window
        ? `已在 ${desktop} 启动 ${path}（pid ${res.pid}），窗口「${res.window.title || "无标题"}」`
        : `已在 ${desktop} 启动 ${path}（pid ${res.pid}），但还没等到窗口`,
    );
    await refreshStatusOnly();
    const w = await callOp<{ windows: WindowInfo[] }>("windows", { desktop });
    if (w.ok && w.data) {
      const ws = stageOrder(w.data.windows ?? []);
      setWindows(ws);
      const target =
        (res.window && ws.some((x) => x.hwnd === res.window!.hwnd) ? res.window.hwnd : null) ??
        ws.find((x) => x.pid === res.pid)?.hwnd ??
        ws[0]?.hwnd ??
        null;
      if (target != null) await selectWindow(target);
    }
    await refreshStatusOnly();
  }

  // Live refresh loop (Alpha 10): while enabled, quietly re-read the selected
  // desktop's window list and re-capture its current window so the stage (and
  // an attached task desktop being driven by the harness) stays current
  // without manual clicks. It never flips `busy` (no spinner, no log spam),
  // skips ticks while another call is in flight, and stops when disabled or
  // when there is nothing selected.
  useEffect(() => {
    if (!live) return;
    let cancelled = false;
    const tick = async () => {
      const cur = liveState.current;
      if (pollBusy.current || cur.busy || !cur.live || !cur.desktop || cur.hwnd == null) return;
      pollBusy.current = true;
      try {
        const w = await callOp<{ windows: WindowInfo[] }>("windows", { desktop: cur.desktop });
        if (cancelled || !w.ok || !w.data) return;
        const ws = stageOrder(w.data.windows ?? []);
        setWindows(ws);
        const latest = liveState.current;
        const keep = latest.hwnd != null && ws.some((x) => x.hwnd === latest.hwnd);
        const target = keep ? latest.hwnd : (ws[0]?.hwnd ?? null);
        if (target == null) {
          setHwnd(null);
          setShot(null);
          return;
        }
        if (target !== latest.hwnd) {
          setHwnd(target);
          setShot(null);
          setControls(null);
          setFind(null);
          setLastAct(null);
          setQuery("");
        }
        const r = await callOp<ShotMeta>("screenshot", { window: target });
        if (cancelled || !r.ok || !r.image || !r.data) return;
        if (!liveState.current.live) return;
        setShot({ url: r.image, meta: r.data, at: Date.now(), seq: ++shotSeq.current });
      } finally {
        pollBusy.current = false;
      }
    };
    const id = window.setInterval(() => void tick(), LIVE_INTERVAL_MS);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [live]);

  // Smoke hook: lets scripts/smoke.mjs read a compact state snapshot.
  useEffect(() => {
    window.__VDMCP_SMOKE__ = () => ({
      title: document.title,
      theme: document.documentElement.dataset.theme ?? "light",
      bridge: typeof window.vdmcp !== "undefined",
      selected_desktop: desktop,
      attached: (status?.desktops ?? []).filter((d) => d.attached).map((d) => d.name),
      tasks: tasks.map((t) => ({
        task_id: t.task_id,
        desktop: t.desktop,
        state: t.state,
        running: !!t.running,
        current_op: t.current_op ?? null,
        executed: t.executed ?? 0,
        total: t.total ?? 0,
      })),
      windows: windows.length,
      shot: shot ? { width: shot.meta.width, height: shot.meta.height } : null,
      shot_seq: shot?.seq ?? 0,
      controls: controls?.length ?? null,
      task: getTaskSnapshot(),
      panels: document.querySelectorAll(".panel").length,
      actions_open: actionsOpen,
      palette_open: paletteOpen,
      live,
      version: status?.version ?? null,
      diagnostics: diagPath,
    });
    return () => {
      delete window.__VDMCP_SMOKE__;
    };
  }, [desktop, windows.length, shot, controls, status, tasks, actionsOpen, paletteOpen, live, diagPath]);

  // ── Command palette entries: everything reachable without hunting for it ──
  const desktops = status?.desktops ?? [];
  const attachedNames = new Set(desktops.filter((d) => d.attached).map((d) => d.name));
  const pendingTasks = tasks.filter((t) => t.desktop && !attachedNames.has(t.desktop));
  const selectedDesktop = desktops.find((d) => d.name === desktop) ?? null;

  const commands: PaletteCommand[] = [
    {
      id: "new-desktop",
      group: "操作",
      label: COPY.newDesktop,
      icon: "plus",
      keywords: "new create desktop open 桌面",
      run: () => void handleNewDesktop(),
    },
    {
      id: "refresh",
      group: "操作",
      label: "刷新状态",
      icon: "refresh",
      keywords: "refresh status reload",
      run: () => void handleRefresh(),
    },
    {
      id: "scan",
      group: "操作",
      label: "扫描控件",
      hint: hwnd != null ? undefined : "先选择窗口",
      icon: "scan",
      keywords: "scan uia controls 扫描",
      run: () => {
        if (hwnd != null) void handleScan();
      },
    },
    {
      id: "act",
      group: "操作",
      label: "查找与调用控件…",
      icon: "find",
      keywords: "find invoke set value act 查找 调用 操作",
      run: () => openActions("find"),
    },
    {
      id: "input",
      group: "操作",
      label: "原始输入…",
      icon: "input",
      keywords: "input click text key 输入 点击 按键",
      run: () => openActions("input"),
    },
    {
      id: "launch",
      group: "操作",
      label: "启动程序…",
      icon: "launch",
      keywords: "launch run exe path 启动 程序",
      run: () => openActions("launch"),
    },
    ...(selectedDesktop?.attached
      ? [
          {
            id: "detach-current",
            group: "操作",
            label: `解除附着 ${selectedDesktop.name}`,
            icon: "detach" as const,
            keywords: "detach unplug 解除 附着",
            run: () => void handleCloseDesktop(selectedDesktop.name),
          },
        ]
      : selectedDesktop
        ? [
            {
              id: "close-current",
              group: "操作",
              label: `关闭桌面 ${selectedDesktop.name}`,
              icon: "detach" as const,
              keywords: "close destroy 关闭 桌面",
              run: () => void handleCloseDesktop(selectedDesktop.name),
            },
          ]
        : []),
    {
      id: "capture",
      group: "操作",
      label: "截屏",
      hint: hwnd != null ? undefined : "先选择窗口",
      icon: "camera",
      keywords: "capture screenshot 截屏 画面",
      run: () => {
        if (hwnd != null) void capture(hwnd);
      },
    },
    {
      id: "tab-controls",
      group: "面板",
      label: "控件列表",
      icon: "controls",
      keywords: "controls dock tab 控件",
      run: () => setTab("controls"),
    },
    {
      id: "tab-activity",
      group: "面板",
      label: "活动日志",
      icon: "activity",
      keywords: "activity log dock tab 活动 日志",
      run: () => setTab("activity"),
    },
    {
      id: "tab-task",
      group: "面板",
      label: "任务台",
      icon: "task",
      keywords: "task harness dock tab 任务",
      run: () => setTab("task"),
    },
    {
      id: "live",
      group: "面板",
      label: live ? "关闭实时刷帧" : "开启实时刷帧",
      icon: "activity",
      keywords: "live refresh poll auto 实时 刷帧 自动 刷新",
      run: () => toggleLive(),
    },
    {
      id: "diagnostics",
      group: "工具",
      label: "导出诊断包",
      icon: "download",
      keywords: "diagnostics bundle support zip 诊断 打包 日志 导出",
      run: () => void handleExportDiagnostics(),
    },
    {
      id: "theme",
      group: "面板",
      label: theme === "dark" ? "切换到浅色" : "切换到深色",
      icon: "theme",
      keywords: "theme light dark appearance 主题 浅色 深色",
      run: () => applyTheme(theme === "dark" ? "light" : "dark"),
    },
    ...desktops.map((d) => ({
      id: `desk-${d.name}`,
      group: "切换到桌面",
      label: d.name,
      hint: d.attached ? "附着" : d.windows != null ? `${d.windows} 个窗口` : undefined,
      icon: "desktop" as const,
      keywords: `desktop switch 切换 桌面 ${d.name}`,
      run: () => {
        if (d.name !== desktop) void selectDesktop(d.name);
      },
    })),
    ...pendingTasks.map((t) => ({
      id: `attach-${t.desktop}`,
      group: "任务桌面",
      label: `附着 ${t.desktop}`,
      hint: t.task_id,
      icon: "attach" as const,
      keywords: `attach task harness 附着 任务 ${t.task_id} ${t.desktop}`,
      run: () => {
        if (t.desktop) void handleAttachTask(t.desktop);
      },
    })),
  ];

  return (
    <div className="app">
      <Sidebar
        env={env}
        status={status}
        error={error}
        busy={busy}
        theme={theme}
        desktops={desktops}
        tasks={tasks}
        selected={desktop}
        onSelect={(name) => {
          if (name !== desktop) void selectDesktop(name);
        }}
        onNew={() => void handleNewDesktop()}
        onCloseDesktop={(name) => void handleCloseDesktop(name)}
        onAttachTask={(name) => void handleAttachTask(name)}
        onRefresh={() => void handleRefresh()}
        onToggleTheme={() => applyTheme(theme === "dark" ? "light" : "dark")}
        onExportDiagnostics={() => void handleExportDiagnostics()}
        exportingDiagnostics={diagBusy}
      />

      <main className={`workbench${tab === "task" ? " is-tasks" : ""}${desktop ? "" : " no-desktop"}`}>
        <WindowStage
          desktop={desktop}
          desktopInfo={selectedDesktop}
          windows={windows}
          hwnd={hwnd}
          shot={shot}
          controls={controls}
          busy={busy}
          error={error}
          platformSupported={status?.platform_supported ?? true}
          onSelectWindow={(h) => {
            if (h !== hwnd) void selectWindow(h);
          }}
          onCapture={() => hwnd != null && void capture(hwnd)}
          onNewDesktop={() => void handleNewDesktop()}
          onFocusLaunch={() => openActions("launch")}
          onOpenActions={openActions}
          onOpenPalette={openPalette}
        />

        <Dock
          desktop={desktop}
          hwnd={hwnd}
          shot={shot}
          controls={controls}
          tab={tab}
          activity={activity}
          pickedName={query.trim() || null}
          busy={busy}
          live={live}
          onToggleLive={toggleLive}
          onSetTab={setTab}
          onScan={() => void handleScan()}
          onCapture={() => hwnd != null && void capture(hwnd)}
          onPickControl={handlePickControl}
          onLog={pushLog}
          onTasksChanged={() => void refreshTasks()}
          onTaskClosed={(name) => void handleTaskClosed(name)}
        />

        {actionsOpen && (
          <Inspector
            desktop={desktop}
            hwnd={hwnd}
            env={env}
            status={status}
            busy={busy}
            find={find}
            lastAct={lastAct}
            query={query}
            setQuery={setQuery}
            focus={actionsFocus}
            onClose={() => setActionsOpen(false)}
            onFind={(q) => void handleFind(q)}
            onAct={(action, text) => void handleAct(action, text)}
            onInput={(payload) => void handleInput(payload)}
            onLaunch={(path, argsStr) => void handleLaunch(path, argsStr)}
          />
        )}
      </main>

      {paletteOpen && <CommandPalette commands={commands} onClose={closePalette} />}
    </div>
  );
}