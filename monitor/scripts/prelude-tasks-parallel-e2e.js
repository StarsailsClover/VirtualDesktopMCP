// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Renderer-side E2E prelude for the Alpha 13 parallel task console. Executed
// inside the real Electron renderer by `electron/main.cjs`; it only clicks real
// DOM elements (no direct IPC calls), so every step goes through
// React → preload → IPC → vdmcp-harness → per-task vdmcp-mcp → private desktop.
//
// Flow:
//   A. create task A and task B (two tasks listed, A selected then B selected)
//   B. run plan on A with wait:false → still running → select B → run plan on B
//      → both running at the same time (running_count 2, progress bar, 3/6-ish)
//      → step / screenshot buttons disabled while running
//   C. wait until both finish: each 6/6 ok (launch, sleep 700, scan, find,
//      act invoke, expect "Count: 1"); task list shows both tasks
//   D. select A → runline "6/6 全部通过" → 任务截屏 → PNG; select B → 任务截屏
//   E. task D: long sleep 8000 → run in background → 取消并关闭 → D removed,
//      list back to 2 tasks, remained on a finished task
//   F. final state for the screenshot: task C runs a 6000 ms sleep in the
//      background → progress bar visible with "0/1 · sleep" (cleaned up by the
//      smoke teardown after capture)
//
// Globals injected by scripts/smoke.mjs: window.__VDMCP_SMOKE_PRELUDE_OPTS__ = { target, mode }

(async () => {
  const opts = window.__VDMCP_SMOKE_PRELUDE_OPTS__ || {};
  const steps = [];
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  const until = async (label, fn, timeout = 25000, stepMs = 120) => {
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
  const idle = () => !document.querySelector(".spin");
  const btn = (action) => document.querySelector(`.dock [data-action="${action}"]`);
  const text = (sel) => (document.querySelector(sel)?.textContent ?? "").replace(/\s+/g, " ").trim();
  const items = () => [...document.querySelectorAll(".dock .task-item")];

  const setValue = (el, value) => {
    const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
    setter.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  };

  const setGoalAndPlan = async (goal, plan) => {
    setValue(await until("任务目标输入框", () => document.getElementById("vdmcp-task-goal")), goal);
    setValue(await until("任务计划输入框", () => document.getElementById("vdmcp-task-plan")), JSON.stringify(plan, null, 2));
    await sleep(120);
  };

  const startTask = async (label) => {
    const b = await until("开始任务按钮可用", () => {
      const el = btn("task-start");
      return el && !el.disabled ? el : null;
    });
    const prevId = taskSnap().task_id ?? null;
    b.click();
    steps.push(`click:start:${label}`);
    await until(`${label} 已创建并被选中`, () => {
      const t = taskSnap();
      return t.task_id && t.task_id !== prevId && t.desktop && !t.running && idle();
    }, 30000);
    await sleep(200);
  };

  if (!opts.target) throw new Error("prelude: opts.target 为空");
  const wantTheme = opts.mode === "dark" ? "dark" : "light";
  if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
    document.querySelector('[data-action="theme"]').click();
    await sleep(300);
  }

  const taskTab = await until("任务标签", () => document.querySelector('.dock [data-action="tab-task"]'));
  taskTab.click();
  await sleep(250);

  const plan = [
    { op: "launch", path: opts.target },
    { op: "sleep", ms: 700 },
    { op: "scan" },
    { op: "find", query: "Increment" },
    { op: "act", query: "Increment", action: "invoke" },
    { op: "expect", kind: "text", text: "Count: 1" },
  ];

  // ── A. two tasks ─────────────────────────────────────────────────────
  await setGoalAndPlan("任务 A：点击 Increment → Count: 1", plan);
  await startTask("A");
  const taskA = taskSnap().task_id;
  const desktopA = taskSnap().desktop;
  const pidA = taskSnap().pid ?? null;

  await setGoalAndPlan("任务 B：并行跑同一计划", plan);
  await startTask("B");
  const taskB = taskSnap().task_id;
  const desktopB = taskSnap().desktop;
  if (!taskA || !taskB || taskA === taskB) throw new Error(`任务 A/B 未分开：${taskA} / ${taskB}`);
  if (desktopA === desktopB) throw new Error(`任务 A/B 桌面相同：${desktopA}`);
  await until("任务列表出现两行", () => items().length === 2 && taskSnap().tasks?.length === 2);
  steps.push(`tasks:${taskA},${taskB}`);

  // ── B. background run on A, then on B while A is running ────────────
  const clickRun = async (label) => {
    const b = await until(`${label} 运行按钮可用`, () => {
      const el = btn("task-run");
      return el && !el.disabled ? el : null;
    });
    b.click();
    steps.push(`click:run:${label}`);
    await until(`${label} 进入后台运行`, () => {
      const t = taskSnap();
      return t.task_id === (label === "A" ? taskA : taskB) && t.running === true && !document.querySelector(".dock .spin");
    }, 15000, 60);
  };
  const selectItem = async (id, label, predicate) => {
    const el = items().find((x) => x.getAttribute("data-task-id") === id);
    if (!el) throw new Error(`找不到任务行 ${label}`);
    el.click();
    await until(`选中任务 ${label}`, () => taskSnap().task_id === id && (!predicate || predicate(taskSnap())));
    await sleep(120);
  };

  // select A in the real task list, then submit its plan
  await selectItem(taskA, "A", (t) => t.running === false);
  await clickRun("A");
  const seenA = { running: true, current_op: taskSnap().current_op ?? null };

  // select B while A is running, keep the plan text, submit B too
  await selectItem(taskB, "B", (t) => t.running === false);
  await clickRun("B");

  await until("两个任务同时在后台运行", () => {
    const t = taskSnap();
    return t.running_count === 2 && (t.tasks || []).filter((x) => x.running).length === 2 && idle();
  }, 10000, 80);
  const bothRunning = taskSnap().tasks.map((t) => ({
    task_id: t.task_id,
    running: t.running,
    executed: t.executed,
    total: t.total,
    current_op: t.current_op,
  }));
  steps.push(`both-running:${JSON.stringify(bothRunning.map((t) => `${t.executed}/${t.total}${t.current_op ? `@${t.current_op}` : ""}`))}`);

  // while running: single-step and screenshot must be disabled
  const disabledWhileRunning = {
    step: !!btn("task-step")?.disabled,
    shot: !!btn("task-shot")?.disabled,
    close: !btn("task-close")?.disabled,
  };
  if (!disabledWhileRunning.step || !disabledWhileRunning.shot || !disabledWhileRunning.close) {
    throw new Error(`运行中按钮状态异常：${JSON.stringify(disabledWhileRunning)}`);
  }
  if (!document.querySelector(".task-progress .task-progress-track")) {
    throw new Error("运行中没有出现进度条");
  }
  const listText = items().map((el) => (el.textContent || "").replace(/\s+/g, " ").trim());
  if (!listText.every((s) => s.includes("运行中"))) {
    throw new Error(`任务列表没有同时显示运行中：${JSON.stringify(listText)}`);
  }

  // ── C. both finish ──────────────────────────────────────────────────
  await until("两个后台计划都结束", () => {
    const t = taskSnap();
    return t.running_count === 0 && (t.tasks || []).length === 2 && (t.tasks || []).every((x) => !x.running && x.step_count === 6 && x.failed_count === 0);
  }, 60000, 150);
  await sleep(300);
  await until("选中任务 B 的结论出现", () => text(".task-runline").includes("6/6 步") && text(".task-runline").includes("全部通过"), 8000);
  const finishedTasks = taskSnap().tasks.map((t) => ({
    task_id: t.task_id,
    state: t.state,
    running: t.running,
    step_count: t.step_count,
    failed_count: t.failed_count,
  }));
  steps.push("both-finished:6/6+6/6");

  // ── D. select A → verdict → screenshot; then screenshot B ───────────
  const shotFor = async (id, label) => {
    const el = items().find((x) => x.getAttribute("data-task-id") === id);
    if (!el) throw new Error(`找不到任务行 ${id}`);
    el.click();
    await until(`选中任务 ${label}`, () => taskSnap().task_id === id && taskSnap().running === false && idle(), 8000);
    await until(`${label} 结论为全部通过`, () => text(".task-runline").includes("全部通过"), 8000);
    const b = await until(`${label} 截屏按钮可用`, () => {
      const x = btn("task-shot");
      return x && !x.disabled ? x : null;
    });
    b.click();
    await until(`${label} 任务截屏出现`, () => {
      const t = taskSnap();
      return t && t.shot && t.shot.width > 0 && idle();
    }, 20000);
    await sleep(200);
    const img = document.querySelector(".task-shot img");
    steps.push(`shot:${label}:${taskSnap().shot.width}x${taskSnap().shot.height}:${img?.src?.length ?? 0}`);
  };
  await shotFor(taskA, "A");
  await shotFor(taskB, "B");
  await until("任务列表仍为两行", () => items().length === 2 && taskSnap().tasks?.length === 2);

  // ── E. long sleep task D → cancel via 取消并关闭 ────────────────────
  await setGoalAndPlan("任务 D：长 sleep，将被取消", [{ op: "sleep", ms: 8000 }]);
  await startTask("D");
  const taskD = taskSnap().task_id;
  await until("任务列表变为三行", () => items().length === 3);
  const runD = await until("任务 D 运行按钮可用", () => {
    const el = btn("task-run");
    return el && !el.disabled ? el : null;
  });
  runD.click();
  await until("任务 D 在 sleep 中", () => {
    const t = taskSnap();
    return t.task_id === taskD && t.running === true && t.current_op === "sleep";
  }, 12000, 80);
  const progressTextD = text(".task-progress-text");
  const closeBtn = await until("取消并关闭按钮可用", () => {
    const el = btn("task-close");
    return el && !el.disabled ? el : null;
  });
  if (!(closeBtn.textContent || "").includes("取消并关闭")) {
    throw new Error(`运行中关闭按钮文案不对：${closeBtn.textContent}`);
  }
  const t0 = Date.now();
  closeBtn.click();
  steps.push("click:cancel-close:D");
  await until("任务 D 已取消并移除", () => {
    const t = taskSnap();
    return items().length === 2 && (t.tasks || []).length === 2 && !(t.tasks || []).some((x) => x.task_id === taskD) && idle();
  }, 12000, 80);
  const cancelMs = Date.now() - t0;
  await sleep(250);
  const afterCancelId = taskSnap().task_id;
  if (!afterCancelId || afterCancelId === taskD) throw new Error(`取消后没有落到剩余任务：${afterCancelId}`);
  // the activity log lives on its own dock tab: switch, confirm the cancel
  // record, then come back (TaskPanel remounts and re-hydrates the list)
  const actTab = await until("活动标签", () => document.querySelector('.dock [data-action="tab-activity"]'));
  actTab.click();
  await until("活动日志出现取消并关闭记录", () => (document.querySelector(".dock")?.innerText || "").includes("已取消运行并关闭"), 8000);
  const backTab = await until("任务标签", () => document.querySelector('.dock [data-action="tab-task"]'));
  backTab.click();
  await until("任务台重新挂载并列出两行", () => items().length === 2 && idle(), 8000);
  steps.push(`cancelled:D:${cancelMs}ms`);

  // ── F. final visual: task C running a long sleep in the background ───
  await setGoalAndPlan("任务 C：后台运行中（演示进度）", [{ op: "launch", path: opts.target }, { op: "sleep", ms: 6000 }]);
  await startTask("C");
  const runC = await until("任务 C 运行按钮可用", () => {
    const el = btn("task-run");
    return el && !el.disabled ? el : null;
  });
  runC.click();
  await until("任务 C 在后台运行并显示进度", () => {
    const t = taskSnap();
    const bar = document.querySelector(".task-progress .task-progress-track");
    const fill = document.querySelector(".task-progress-fill");
    const w = fill ? parseFloat(fill.style.width) || 0 : 0;
    return t.task_id && t.running === true && t.current_op === "sleep" && t.running_count === 1 && items().length === 3 && bar && w >= 0 && idle();
  }, 12000, 60);
  await sleep(200);

  // keep the task list + progress in view for the screenshot
  const dockBody = document.querySelector(".dock-body");
  if (dockBody) dockBody.scrollTop = 0;
  await sleep(200);

  return {
    ok: true,
    steps,
    taskA,
    taskB,
    desktopA,
    desktopB,
    pidA,
    seenA,
    bothRunning,
    disabledWhileRunning,
    listText,
    finishedTasks,
    progressTextD,
    cancelMs,
    finalProgress: text(".task-progress-text"),
    finalItems: items().length,
    finalRunning: taskSnap().running_count,
    finalSelected: taskSnap().task_id,
    state: taskSnap(),
  };
})();