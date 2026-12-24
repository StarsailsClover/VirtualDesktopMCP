// SPDX-License-Identifier: AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 15 renderer-side E2E prelude for the state filter + runtime
// concurrency cap round. Run the monitor with `VDMCP_HARNESS_MAX_RUNNING=1`
// in its environment (the harness child inherits it):
//
//   A/B/C tasks (C stays idle). Status line shows 「运行中 0/1」.
//   A runs `launch + sleep 3500` → 1/1 at cap; selecting idle B shows
//   「运行中 1/1 · 已达并发上限」 and 运行计划 disabled.
//   Raise the cap through the UI (`#vdmcp-max-running` = 2 → 应用,
//   `data-action="task-apply-max"`) → snapshot max_running 2, max_draft "2";
//   status for B is 「运行中 1/2」 without the cap hint, 运行计划 enabled.
//   B runs `launch + sleep 6000` → 2/2, both running.
//   State filter `#vdmcp-task-filter-state`:
//     running → A,B (2) · idle → C (1) · completed → empty hint ·
//     failed → empty hint · all → 3.
//   A & B finish → completed → 2 (A,B rows read 完成 4/4 / 完成 3/3? see below) ·
//   failed → empty · idle → C.
//   C runs a failing plan → row 「失败 · 第 2 步 expect」 → failed filter → only C;
//   completed → A,B; 只看运行中 with completed → empty; toggle back → 2; all → 3.
//   Cap validation: "0" and "17" → 本地拒绝「并发上限必须是 1–16 的整数」,
//   harness cap untouched; "3" → 应用 → max_running 3; back to "2".
//   Final visual: state = failed → one row (C, failed), cap input 2.
//
// Globals injected by scripts/smoke.mjs: window.__VDMCP_SMOKE_PRELUDE_OPTS__ = { target, mode }

(async () => {
  const opts = window.__VDMCP_SMOKE_PRELUDE_OPTS__ || {};
  const steps = [];
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  const until = async (label, fn, timeout = 25000, stepMs = 100) => {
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
  const wraps = () => [...document.querySelectorAll(".dock .task-item-wrap")];
  const rowBtn = (id) => document.querySelector(`.dock .task-item-wrap [data-action="task-select"][data-task-id="${id}"]`);
  const rowText = (id) => (rowBtn(id)?.textContent ?? "").replace(/\s+/g, " ").trim();
  const taskById = (id) => (taskSnap().tasks || []).find((t) => t.task_id === id);

  const setValue = (el, value) => {
    const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
    setter.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  };

  const setSelect = (el, value) => {
    const setter = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set;
    setter.call(el, value);
    el.dispatchEvent(new Event("change", { bubbles: true }));
  };

  const setGoalAndPlan = async (goal, plan) => {
    setValue(await until("任务目标输入框", () => document.getElementById("vdmcp-task-goal")), goal);
    setValue(await until("任务计划输入框", () => document.getElementById("vdmcp-task-plan")), JSON.stringify(plan, null, 2));
    await sleep(100);
  };

  const setPlan = async (plan) => {
    setValue(await until("任务计划输入框", () => document.getElementById("vdmcp-task-plan")), JSON.stringify(plan, null, 2));
    await sleep(100);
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
    await sleep(150);
  };

  const selectItem = async (id, label, predicate) => {
    const el = await until(`${label} 任务行`, () => rowBtn(id));
    el.click();
    await until(`选中任务 ${label}`, () => taskSnap().task_id === id && (!predicate || predicate(taskSnap())));
    await sleep(100);
  };

  const clickRun = async (label, id) => {
    const b = await until(`${label} 运行按钮可用`, () => {
      const el = btn("task-run");
      return el && !el.disabled ? el : null;
    });
    b.click();
    steps.push(`click:run:${label}`);
    await until(`${label} 进入后台运行`, () => {
      const t = taskSnap();
      return t.task_id === id && t.running === true && idle();
    }, 15000, 60);
  };

  const stateSelect = () => document.getElementById("vdmcp-task-filter-state");
  const setStateFilter = async (value) => {
    const el = await until("状态筛选下拉框", () => stateSelect());
    setSelect(el, value);
    await until(`状态筛选生效 ${value}`, () => taskSnap().filter_state === value);
    await sleep(120);
  };

  const capInput = () => document.getElementById("vdmcp-max-running");
  const applyCap = async (value, label) => {
    const input = await until("并发上限输入框", () => {
      const el = capInput();
      return el && !el.disabled ? el : null;
    });
    setValue(input, value);
    await sleep(60);
    (await until("应用并发上限按钮", () => {
      const el = btn("task-apply-max");
      return el && !el.disabled ? el : null;
    })).click();
    steps.push(`click:apply-cap:${label}:${value}`);
  };

  const visibleIds = () => wraps().map((w) => (w.querySelector(".task-item")?.getAttribute("data-task-id") || "?"));

  if (!opts.target) throw new Error("prelude: opts.target 为空");
  const wantTheme = opts.mode === "dark" ? "dark" : "light";
  const scrollBottom = opts.mode === "scroll";
  if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
    document.querySelector('[data-action="theme"]').click();
    await sleep(300);
  }

  const taskTab = await until("任务标签", () => document.querySelector('.dock [data-action="tab-task"]'));
  taskTab.click();
  await sleep(250);

  const planA = [
    { op: "launch", path: opts.target },
    { op: "sleep", ms: 3500 },
    { op: "scan" },
    { op: "find", query: "Increment" },
  ];
  const planB = [
    { op: "launch", path: opts.target },
    { op: "sleep", ms: 6000 },
    { op: "scan" },
  ];
  const planFail = [
    { op: "launch", path: opts.target },
    { op: "expect", kind: "text", text: "Alpha15-不存在的控件文本" },
  ];

  // ── tasks A/B/C ─────────────────────────────────────────────────────
  await setGoalAndPlan("任务 A：加并发前先跑起来", planA);
  await startTask("A");
  const A = taskSnap().task_id;
  await setGoalAndPlan("任务 B：等待上限放开", planB);
  await startTask("B");
  const B = taskSnap().task_id;
  await setGoalAndPlan("任务 C：空闲，之后跑失败计划", planFail);
  await startTask("C");
  const C = taskSnap().task_id;
  if (new Set([A, B, C]).size !== 3) throw new Error(`任务未分开：${A} / ${B} / ${C}`);
  await until("三个任务行", () => wraps().length === 3);

  await until("初始上限 1（运行中 0/1）", () => taskSnap().max_running === 1 && taskSnap().max_draft === "1" && text(".task-status-main").includes("运行中 0/1"), 6000);
  const capInitial = { max_running: taskSnap().max_running, draft: taskSnap().max_draft, status: text(".task-status-main") };
  steps.push("cap-initial:1");

  // ── A runs alone → 1/1 cap blocks B ─────────────────────────────────
  await selectItem(A, "A", (t) => t.running === false);
  await setPlan(planA);
  await clickRun("A", A);
  await until("A 运行中且 1/1 已达上限", () => taskSnap().running_count === 1 && taskById(A)?.running === true && taskSnap().max_running === 1 && text(".task-status-main").includes("运行中 1/1") && text(".task-status-main").includes("已达并发上限"), 8000, 80);

  await selectItem(B, "B", (t) => t.running === false);
  await until("B 空闲但运行计划被上限禁用", () => btn("task-run")?.disabled === true && (btn("task-run")?.title || "").includes("并发上限") && text(".task-status-main").includes("运行中 1/1 · 已达并发上限"), 6000);
  const blockedB = { runDisabled: true, runTitle: btn("task-run")?.title || "", status: text(".task-status-main") };
  steps.push("cap-blocked:B@1/1");

  // ── raise the cap through the UI while A is running ─────────────────
  await applyCap("2", "raise");
  await until("上限已改为 2 且输入框同步", () => taskSnap().max_running === 2 && taskSnap().max_draft === "2" && idle() && taskById(A)?.running === true, 8000);
  await until("B 的运行计划按钮恢复可用且状态行为 1/2", () => {
    const run = btn("task-run");
    const main = text(".task-status-main");
    return run && !run.disabled && main.includes("运行中 1/2") && !main.includes("已达并发上限");
  }, 6000);
  const raised = { max_running: taskSnap().max_running, draft: taskSnap().max_draft, status: text(".task-status-main"), runDisabled: !!btn("task-run")?.disabled };
  steps.push("cap-raised:2@1/2");

  // ── B runs → 2/2 ─────────────────────────────────────────────────────
  await setPlan(planB);
  await clickRun("B", B);
  await until("A/B 并行 2/2 已达上限", () => {
    const t = taskSnap();
    const main = text(".task-status-main");
    return t.running_count === 2 && taskById(A)?.running === true && taskById(B)?.running === true && main.includes("运行中 2/2") && main.includes("已达并发上限") && idle();
  }, 8000, 80);
  const atTwo = { running_count: taskSnap().running_count, status: text(".task-status-main") };
  steps.push("cap-at:2/2");

  // ── state filter while A/B are running ──────────────────────────────
  await setStateFilter("running");
  await until("状态=运行中 → 2 行（A/B）", () => visibleIds().length === 2 && visibleIds().includes(A) && visibleIds().includes(B) && !visibleIds().includes(C));
  await setStateFilter("idle");
  await until("状态=未运行 → 1 行（C）", () => visibleIds().length === 1 && visibleIds()[0] === C);
  await setStateFilter("completed");
  await until("状态=已完成 → 空态提示", () => visibleIds().length === 0 && text(".task-filter-empty").includes("没有匹配的任务"));
  await setStateFilter("failed");
  await until("状态=失败 → 空态提示", () => visibleIds().length === 0 && text(".task-filter-empty").includes("没有匹配的任务"));
  await setStateFilter("all");
  await until("状态=全部 → 3 行", () => visibleIds().length === 3);
  const filterWhileRunning = { running: 2, idle: 1, completedEmpty: true, failedEmpty: true, all: 3 };
  steps.push("filter:running");

  // ── A/B finish → completed filter shows them ────────────────────────
  await until("A/B 都已结束", () => {
    const t = taskSnap();
    const a = taskById(A);
    const b = taskById(B);
    return t.running_count === 0 && a && b && a.running === false && b.running === false && a.last_run?.ok === true && b.last_run?.ok === true && idle();
  }, 60000, 150);
  await sleep(300);
  await setStateFilter("completed");
  await until("状态=已完成 → 2 行（A/B）", () => visibleIds().length === 2 && visibleIds().includes(A) && visibleIds().includes(B) && rowText(A).includes("完成 4/4") && rowText(B).includes("完成 3/3"));
  await setStateFilter("idle");
  await until("状态=未运行 → 1 行（C）", () => visibleIds().length === 1 && visibleIds()[0] === C);
  steps.push("filter:completed");

  // ── C failing plan → failed row + failed filter ─────────────────────
  await setStateFilter("all");
  await selectItem(C, "C", () => true);
  await setPlan(planFail);
  await clickRun("C", C);
  await until("C 失败并结算", () => {
    const t = taskSnap();
    const c = taskById(C);
    return t.task_id === C && t.running === false && c && c.running === false && c.last_run && c.last_run.ok === false && c.last_run.failed_step && idle();
  }, 30000, 120);
  await until("C 行标出 失败 · 第 2 步 expect", () => rowText(C).includes("失败 · 第 2 步 expect"));
  await setStateFilter("failed");
  await until("状态=失败 → 仅 C 行", () => visibleIds().length === 1 && visibleIds()[0] === C && !!document.querySelector(`.dock [data-action="task-select"][data-task-id="${C}"] .task-item-state.is-failed`));
  await setStateFilter("completed");
  await until("状态=已完成 → 2 行（A/B）", () => visibleIds().length === 2 && visibleIds().includes(A) && visibleIds().includes(B));
  // 只看运行中 combined with 已完成 → empty; toggle back → 2 rows
  const toggle = await until("只看运行中开关", () => document.querySelector('.dock [data-action="task-filter-running"]'));
  toggle.click();
  await until("已完成 + 只看运行中 → 空态", () => taskSnap().only_running === true && visibleIds().length === 0 && text(".task-filter-empty").includes("没有匹配的任务"));
  toggle.click();
  await until("取消只看运行中 → 2 行", () => taskSnap().only_running === false && visibleIds().length === 2);
  steps.push("filter:failed+combined");

  // ── cap validation + change to 3 then back to 2 ─────────────────────
  await applyCap("0", "invalid-0");
  await until("0 被本地拒绝", () => text(".task-error").includes("并发上限必须是 1–16 的整数") && taskSnap().max_running === 2 && idle());
  const invalidZero = { error: text(".task-error"), max_running: taskSnap().max_running, draft: taskSnap().max_draft };
  await applyCap("17", "invalid-17");
  await until("17 被本地拒绝且上限仍为 2", () => text(".task-error").includes("并发上限必须是 1–16 的整数") && taskSnap().max_running === 2 && taskSnap().max_draft === "17" && idle());
  await applyCap("3", "set-3");
  await until("上限已改为 3", () => taskSnap().max_running === 3 && taskSnap().max_draft === "3" && idle() && text(".task-status-main").includes("运行中 0/3"), 8000);
  const setThree = { max_running: taskSnap().max_running, draft: taskSnap().max_draft, status: text(".task-status-main") };
  await applyCap("2", "back-2");
  await until("上限已改回 2", () => taskSnap().max_running === 2 && taskSnap().max_draft === "2" && idle() && text(".task-status-main").includes("运行中 0/2"), 8000);
  steps.push("cap-validation+3+2");

  // ── final visual: failed filter → only C, cap input 2 ───────────────
  await setStateFilter("failed");
  await until("最终态：失败过滤仅 C 行", () => visibleIds().length === 1 && visibleIds()[0] === C && taskSnap().task_id === C && taskSnap().filter_state === "failed" && capInput()?.value === "2");
  await sleep(150);
  const dockBody = document.querySelector(".dock-body");
  if (dockBody) dockBody.scrollTop = scrollBottom ? dockBody.scrollHeight : 0;
  await sleep(150);

  return {
    ok: true,
    steps,
    A,
    B,
    C,
    capInitial,
    blockedB,
    raised,
    atTwo,
    filterWhileRunning,
    invalidZero,
    setThree,
    final: {
      visible: visibleIds(),
      filter_state: taskSnap().filter_state,
      max_running: taskSnap().max_running,
      max_draft: taskSnap().max_draft,
      status_main: text(".task-status-main"),
      cap_input: capInput()?.value,
      select_value: stateSelect()?.value,
      rows: wraps().map((w) => (w.textContent || "").replace(/\s+/g, " ").trim()),
      tasks: taskSnap().tasks,
    },
  };
})();