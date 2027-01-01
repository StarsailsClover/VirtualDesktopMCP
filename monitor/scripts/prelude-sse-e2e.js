// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 20 renderer-side E2E prelude: monitor consumes harness SSE pushes.
//
//   --mode verify       (Windows real machine, needs opts.target) opens the task
//                       console, waits for `sse_state === "connected"`, runs a
//                       launch → sleep → scan plan in the background. The first
//                       progress row must appear while the plan is still running
//                       with `reconcile_count` unchanged and `sse_events` grown,
//                       and the run must settle (完成 3/3 + history row) before
//                       the 5 s safety reconciliation could fire. Last, a direct
//                       `vd_task_set_max_running` call must update the console's
//                       max_running through `notifications/vdmcp/cap` with no
//                       polling (`reconcile_count` still unchanged).
//   --mode verify-dark  same in the dark theme.
//   --mode connect      (Linux / packaged smoke, no desktop target needed)
//                       connects the SSE stream and proves the cap notification
//                       reaches the renderer through main → preload with
//                       `reconcile_count` unchanged.
//   --mode connect-dark same in the dark theme.
//
// Globals injected by scripts/smoke.mjs: window.__VDMCP_SMOKE_PRELUDE_OPTS__ = { target, mode }

(async () => {
  const opts = window.__VDMCP_SMOKE_PRELUDE_OPTS__ || {};
  const mode = String(opts.mode || "verify");
  const full = mode === "verify" || mode === "verify-dark";
  const steps = [];
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  const until = async (label, fn, timeout = 25000, stepMs = 80) => {
    const t0 = Date.now();
    for (;;) {
      let value;
      try {
        value = fn();
      } catch {
        value = undefined;
      }
      if (value) return value;
      if (Date.now() - t0 > timeout) throw new Error(`E2E 超时：${label}`);
      await sleep(stepMs);
    }
  };

  const snapshot = () => (window.__VDMCP_SMOKE__ ? window.__VDMCP_SMOKE__() : {});
  const taskSnap = () => snapshot().task || {};
  const btn = (action) => document.querySelector(`.dock [data-action="${action}"]`);
  const taskRows = () =>
    [...document.querySelectorAll(".dock .task-item-wrap")].map((r) => (r.textContent ?? "").replace(/\s+/g, " ").trim());
  const historyRows = () =>
    [...document.querySelectorAll(".dock .task-history-row")].map((r) => (r.textContent ?? "").replace(/\s+/g, " ").trim());

  const setValue = (el, value) => {
    const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
    setter.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  };

  const setCapPush = async (label, value) => {
    const before = { events: taskSnap().sse_events ?? 0, reconcile: taskSnap().reconcile_count ?? 0 };
    const r = await window.vdmcp.task("setmax", { max_running: value });
    if (!r.ok || !r.data?.ok) throw new Error(`${label} setmax 失败：${JSON.stringify(r)}`);
    await until(`${label} cap 推送生效（max_running=${value}）`, () => {
      const t = taskSnap();
      return t.max_running === value && (t.sse_events ?? 0) > before.events;
    }, 6000, 25);
    await sleep(220);
    const after = { events: taskSnap().sse_events ?? 0, reconcile: taskSnap().reconcile_count ?? 0, max_running: taskSnap().max_running };
    if (after.reconcile !== before.reconcile) {
      throw new Error(`${label} cap 推送期间发生了状态对账（应纯 SSE 驱动）：before=${JSON.stringify(before)} after=${JSON.stringify(after)}`);
    }
    if (after.max_running !== value) throw new Error(`${label} max_running 未更新：${JSON.stringify(after)}`);
    steps.push(`sse:cap:${value}`);
    return { value, before, after };
  };

  const wantTheme = mode.includes("dark") ? "dark" : "light";
  if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
    document.querySelector('[data-action="theme"]').click();
    await until(`主题切到 ${wantTheme}`, () => (document.documentElement.dataset.theme || "light") === wantTheme, 3000, 50);
  }

  const taskTab = await until("任务标签", () => document.querySelector('.dock [data-action="tab-task"]'), 8000, 50);
  taskTab.click();
  await sleep(200);
  steps.push("open:task-console");

  // The mount-time status call starts the HTTP harness; the SSE stream must
  // attach and report connected to the renderer.
  await until("Harness SSE 已连接", () => taskSnap().sse_state === "connected", 20000, 60);
  await until("挂载/首次连接对账完成", () => (taskSnap().reconcile_count ?? 0) >= 1, 8000, 50);
  await sleep(300);
  const baseline = {
    sse_state: taskSnap().sse_state,
    sse_events: taskSnap().sse_events ?? 0,
    reconcile_count: taskSnap().reconcile_count ?? 0,
  };
  steps.push("sse:connected");

  if (!full) {
    // Linux / packaged smoke: no Windows desktop target. Exercise the cap
    // notification path through main → preload → TaskPanel.
    const capUp = await setCapPush("cap-up", 3);
    const capBack = await setCapPush("cap-back", 4);
    return {
      ok: true,
      phase: "connect",
      mode,
      theme: wantTheme,
      baseline,
      caps: [capUp, capBack],
      final: {
        sse_state: taskSnap().sse_state,
        sse_events: taskSnap().sse_events ?? 0,
        reconcile_count: taskSnap().reconcile_count ?? 0,
        max_running: taskSnap().max_running,
      },
      steps: steps.length,
    };
  }

  if (!opts.target) throw new Error("prelude: full SSE verify requires opts.target");
  const goal = mode.includes("dark") ? "SSE 深色任务：启动、等待并扫描" : "SSE 实时任务：启动、等待并扫描";
  const plan = [{ op: "launch", path: opts.target }, { op: "sleep", ms: 1400 }, { op: "scan" }];

  setValue(await until("任务目标输入框", () => document.getElementById("vdmcp-task-goal")), goal);
  setValue(await until("任务计划输入框", () => document.getElementById("vdmcp-task-plan")), JSON.stringify(plan, null, 2));
  await sleep(100);

  const startBtn = await until("开始任务按钮可用", () => {
    const el = btn("task-start");
    return el && !el.disabled ? el : null;
  });
  startBtn.click();
  steps.push("click:start");
  await until("任务已创建并选中", () => {
    const t = taskSnap();
    return t.task_id && t.desktop && !t.running && taskRows().some((r) => r.includes(goal));
  }, 30000, 80);

  const runBtn = await until("运行计划按钮可用", () => {
    const el = btn("task-run");
    return el && !el.disabled ? el : null;
  });
  const beforeRun = {
    events: taskSnap().sse_events ?? 0,
    reconcile: taskSnap().reconcile_count ?? 0,
    history: taskSnap().history_count ?? 0,
  };
  runBtn.click();
  steps.push("click:run");

  await until("任务进入后台运行", () => {
    const t = taskSnap();
    return t.running === true;
  }, 15000, 20);

  // Observation window: launch done (1/3) while sleep is in flight. This must
  // come from SSE progress pushes, before the 5 s safety reconcile could run
  // and without falling back to the 300 ms poll.
  await until("SSE 推送已完成第 1 步（运行中）", () => {
    const t = taskSnap();
    return t.running === true && (t.executed ?? 0) >= 1 && (t.executed ?? 0) < (t.total ?? 0);
  }, 10000, 15);
  const mid = taskSnap();
  if (mid.reconcile_count !== beforeRun.reconcile) {
    throw new Error(`SSE 进度期间发生了轮询对账：before=${JSON.stringify(beforeRun)} mid=${JSON.stringify({ reconcile_count: mid.reconcile_count, sse_events: mid.sse_events, executed: mid.executed, running: mid.running })}`);
  }
  if ((mid.sse_events ?? 0) <= beforeRun.events) {
    throw new Error(`SSE 事件计数没有增长：before=${beforeRun.events} mid=${mid.sse_events}`);
  }
  steps.push("sse:progress-without-poll");

  await until("任务完成、界面结算并写入历史", () => {
    const t = taskSnap();
    const lr = t.last_run;
    const hs = historyRows();
    return (
      t.running === false &&
      lr &&
      lr.ok === true &&
      lr.executed === 3 &&
      lr.total === 3 &&
      (t.history_count ?? 0) === beforeRun.history + 1 &&
      hs.length >= 1 &&
      hs[0].includes(goal) &&
      hs[0].includes("完成 3/3") &&
      taskRows().some((r) => r.includes("完成 3/3"))
    );
  }, 30000, 40);
  await sleep(250);
  const afterRun = taskSnap();
  if (afterRun.reconcile_count !== beforeRun.reconcile) {
    throw new Error(`完整任务运行期间发生了轮询对账（应纯 SSE 驱动）：before=${JSON.stringify(beforeRun)} after=${JSON.stringify({ reconcile_count: afterRun.reconcile_count, sse_events: afterRun.sse_events, executed: afterRun.executed })}`);
  }
  const deltaEvents = (afterRun.sse_events ?? 0) - beforeRun.events;
  if (deltaEvents < 4) {
    throw new Error(`SSE 任务事件太少（期望 running + progress×3 + finished）：delta=${deltaEvents}`);
  }
  steps.push("sse:finished-without-poll");

  const capUp = await setCapPush("cap-up", 3);
  const capBack = await setCapPush("cap-back", 4);
  steps.push("sse:cap-restored");

  return {
    ok: true,
    phase: "verify",
    mode,
    theme: wantTheme,
    baseline,
    before_run: beforeRun,
    mid: {
      running: mid.running,
      executed: mid.executed,
      total: mid.total,
      sse_events: mid.sse_events,
      reconcile_count: mid.reconcile_count,
    },
    after_run: {
      running: afterRun.running,
      last_run: afterRun.last_run,
      sse_events: afterRun.sse_events,
      reconcile_count: afterRun.reconcile_count,
      sse_state: afterRun.sse_state,
      history_count: afterRun.history_count,
      delta_sse_events: deltaEvents,
    },
    task_rows: taskRows(),
    history_rows: historyRows(),
    caps: [capUp, capBack],
    steps: steps.length,
  };
})();
