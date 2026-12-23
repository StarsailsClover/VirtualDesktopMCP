// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 14 renderer-side E2E prelude for the task-console polish round.
// Run the monitor with `VDMCP_HARNESS_MAX_RUNNING=2` in its environment (the
// harness child inherits it), so the concurrency cap is observable:
//
//   A/B/C tasks: A & B run a 6-step plan in parallel (fills 2/2 slots), while
//   C is idle → 运行计划 disabled + status line 「运行中 2/2 · 已达并发上限」.
//   A/B finish 6/6 → rows read 「完成 6/6」.
//   C runs a failing plan (launch → expect missing text) → row reads
//   「失败 · 第 2 步 expect」 with `.is-failed`, `.task-error` explains step 2,
//   `tasks[].last_run.failed_step = {index:1, op:"expect"}` (no detail call).
//   Rename: A renamed via save button → goal updated in the list + snapshot;
//   B empty name rejected with 「任务名不能为空」, then valid rename, then
//   B closed → 3 rows.
//   Filter: text filter Narrows to C / empty state / clears; 「只看运行中」
//   with nothing running → 0 rows + empty hint, toggles back.
//   Final visual: D & E run `launch + sleep 8000` in the background → 2/2
//   at cap, selected D shows the 50 % progress bar; 「只看运行中」 → 2 rows.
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

  const setGoalAndPlan = async (goal, plan) => {
    setValue(await until("任务目标输入框", () => document.getElementById("vdmcp-task-goal")), goal);
    await setPlan(plan);
  };

  // The plan textarea is shared by every task: set it right before each run.
  const setPlan = async (plan) => {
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

  const selectItem = async (id, label, predicate) => {
    const el = await until(`${label} 任务行`, () => rowBtn(id));
    el.click();
    await until(`选中任务 ${label}`, () => taskSnap().task_id === id && (!predicate || predicate(taskSnap())));
    await sleep(120);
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

  if (!opts.target) throw new Error("prelude: opts.target 为空");
  const wantTheme = opts.mode === "dark" ? "dark" : "light";
  // mode "scroll" (light theme) scrolls the dock to the bottom before capture
  // so the status line, concurrency hint and progress bar are in frame.
  const scrollBottom = opts.mode === "scroll";
  if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
    document.querySelector('[data-action="theme"]').click();
    await sleep(300);
  }

  const taskTab = await until("任务标签", () => document.querySelector('.dock [data-action="tab-task"]'));
  taskTab.click();
  await sleep(250);

  const plan6 = [
    { op: "launch", path: opts.target },
    { op: "sleep", ms: 700 },
    { op: "scan" },
    { op: "find", query: "Increment" },
    { op: "act", query: "Increment", action: "invoke" },
    { op: "expect", kind: "text", text: "Count: 1" },
  ];
  const planFail = [
    { op: "launch", path: opts.target },
    { op: "expect", kind: "text", text: "Alpha14-不存在的控件文本" },
  ];

  // ── A/B/C tasks ─────────────────────────────────────────────────────
  await setGoalAndPlan("任务 A：点击 Increment → Count: 1", plan6);
  await startTask("A");
  const A = taskSnap().task_id;
  await setGoalAndPlan("任务 B：并行跑同一计划", plan6);
  await startTask("B");
  const B = taskSnap().task_id;
  await setGoalAndPlan("任务 C：失败计划（行内失败步）", planFail);
  await startTask("C");
  const C = taskSnap().task_id;
  if (new Set([A, B, C]).size !== 3) throw new Error(`任务未分开：${A} / ${B} / ${C}`);
  await until("三个任务行", () => wraps().length === 3);

  // env cap visible in the console
  await until("状态行显示并发上限 0/2", () => text(".task-status-main").includes("运行中 0/2") && taskSnap().max_running === 2, 6000);
  steps.push("max_running:2");

  // ── A & B running → 2/2 cap; C idle cannot start ────────────────────
  await selectItem(A, "A", (t) => t.running === false);
  await setPlan(plan6);
  await clickRun("A", A);
  await selectItem(B, "B", (t) => t.running === false);
  await setPlan(plan6);
  await clickRun("B", B);
  await until("两个任务同时后台运行", () => taskSnap().running_count === 2 && taskById(A)?.running && taskById(B)?.running && idle(), 8000, 80);

  await selectItem(C, "C", (t) => t.running === false);
  await until("选中 C 时显示已达并发上限", () => text(".task-status-main").includes("运行中 2/2") && text(".task-status-main").includes("已达并发上限"), 5000);
  const capState = {
    runDisabled: !!btn("task-run")?.disabled,
    runTitle: btn("task-run")?.title || "",
    statusText: text(".task-status-main"),
  };
  if (!capState.runDisabled) throw new Error(`达到并发上限时运行计划仍可点击：${JSON.stringify(capState)}`);
  if (!capState.runTitle.includes("并发上限")) throw new Error(`运行按钮提示缺少并发上限：${capState.runTitle}`);
  steps.push("cap-blocked:C");

  // ── A & B finish 6/6 ────────────────────────────────────────────────
  await until("A/B 结束且各 6/6", () => {
    const t = taskSnap();
    const a = taskById(A);
    const b = taskById(B);
    return t.running_count === 0 && (t.tasks || []).length === 3 && a && b && a.running === false && b.running === false && a.step_count === 6 && b.step_count === 6 && a.failed_count === 0 && b.failed_count === 0 && idle();
  }, 60000, 150);
  await sleep(300);
  await until("A/B 行显示 完成 6/6", () => rowText(A).includes("完成 6/6") && rowText(B).includes("完成 6/6"), 8000);
  await selectItem(A, "A", () => true);
  await until("A 结论行全部通过", () => text(".task-runline").includes("6/6 步") && text(".task-runline").includes("全部通过"), 8000);
  const doneRows = { a: rowText(A), b: rowText(B) };
  steps.push("rows-complete:6/6");

  // ── C failing plan → inline failed step on its row ──────────────────
  await selectItem(C, "C", () => true);
  await setPlan(planFail);
  await clickRun("C", C);
  await until("C 失败并结算", () => {
    const t = taskSnap();
    const c = taskById(C);
    return t.task_id === C && t.running === false && c && c.running === false && c.last_run && c.last_run.ok === false && c.last_run.failed_step && idle();
  }, 30000, 120);
  await until("C 行直接标出第 2 步 expect", () => rowText(C).includes("失败 · 第 2 步 expect"), 6000);
  await until("C 错误提示第 2 步", () => text(".task-error").includes("计划在第 2 步（expect）失败"), 6000);
  const cRow = {
    text: rowText(C),
    failedClass: !!document.querySelector(`.dock [data-action="task-select"][data-task-id="${C}"] .task-item-state.is-failed`),
    last_run: taskById(C)?.last_run,
  };
  if (!cRow.failedClass) throw new Error("C 行缺少 is-failed 样式");
  if (cRow.last_run?.failed_step?.index !== 1 || cRow.last_run?.failed_step?.op !== "expect") {
    throw new Error(`C 的 last_run.failed_step 不对：${JSON.stringify(cRow.last_run)}`);
  }
  steps.push("failed-step-inline:C:2:expect");

  // ── rename A (valid) ────────────────────────────────────────────────
  const newGoalA = "任务 A：点击 Increment → Count: 1（已重命名）";
  await selectItem(A, "A", () => true);
  (await until("A 重命名按钮", () => document.querySelector(`.dock [data-action="task-rename"][data-task-id="${A}"]`))).click();
  let rinput = await until("重命名输入框", () => document.querySelector('.dock [data-action="task-rename-input"]'));
  setValue(rinput, newGoalA);
  await sleep(80);
  (await until("保存重命名按钮", () => document.querySelector('.dock [data-action="task-rename-save"]'))).click();
  await until("A 重命名生效", () => rowText(A).includes("已重命名") && !document.querySelector('.dock [data-action="task-rename-input"]') && idle(), 8000);
  await until("快照里 A 的 goal 更新", () => taskById(A)?.goal === newGoalA, 5000);
  steps.push("rename:A");

  // ── rename B: empty rejected, then valid; close B ───────────────────
  await selectItem(B, "B", () => true);
  (await until("B 重命名按钮", () => document.querySelector(`.dock [data-action="task-rename"][data-task-id="${B}"]`))).click();
  rinput = await until("重命名输入框 B", () => document.querySelector('.dock [data-action="task-rename-input"]'));
  setValue(rinput, "   ");
  await sleep(60);
  (await until("保存重命名按钮 B", () => document.querySelector('.dock [data-action="task-rename-save"]'))).click();
  await until("空任务名被拒绝", () => text(".task-error").includes("任务名不能为空") && !!document.querySelector('.dock [data-action="task-rename-input"]'), 5000);
  const newGoalB = "任务 B：已改名";
  setValue(document.querySelector('.dock [data-action="task-rename-input"]'), newGoalB);
  await sleep(60);
  (await until("保存重命名按钮 B2", () => document.querySelector('.dock [data-action="task-rename-save"]'))).click();
  await until("B 重命名生效", () => rowText(B).includes("已改名") && !document.querySelector('.dock [data-action="task-rename-input"]') && idle(), 8000);
  await until("改名后 B 仍选中", () => taskSnap().task_id === B && taskSnap().running === false, 5000);
  steps.push("rename:B:validation");

  const closeB = await until("关闭 B 按钮可用", () => {
    const el = btn("task-close");
    return el && !el.disabled ? el : null;
  });
  closeB.click();
  await until("B 已关闭，剩 2 行", () => wraps().length === 2 && (taskSnap().tasks || []).length === 2 && !taskById(B) && idle(), 8000);
  await sleep(200);
  steps.push("close:B");

  // ── filter ──────────────────────────────────────────────────────────
  const filterInput = await until("过滤输入框", () => document.getElementById("vdmcp-task-filter"));
  setValue(filterInput, "失败计划");
  await until("文本过滤命中 C", () => wraps().length === 1 && rowText(C).length > 0, 5000);
  setValue(filterInput, "不存在的关键词zzz");
  await until("过滤无结果空态", () => !!document.querySelector(".task-filter-empty") && wraps().length === 0, 5000);
  setValue(filterInput, "");
  await until("清空过滤回到 2 行", () => wraps().length === 2, 5000);
  const toggle = await until("只看运行中开关", () => document.querySelector('.dock [data-action="task-filter-running"]'));
  toggle.click();
  await until("只看运行中：无运行任务时 0 行 + 空态", () => wraps().length === 0 && !!document.querySelector(".task-filter-empty") && toggle.getAttribute("aria-pressed") === "true", 5000);
  toggle.click();
  await until("关闭只看运行中：2 行", () => wraps().length === 2 && toggle.getAttribute("aria-pressed") === "false", 5000);
  steps.push("filter:ok");

  // ── final visual: D & E run at 1/2 · sleep in parallel (2/2 at cap) ──
  const planSlow = [
    { op: "launch", path: opts.target },
    { op: "sleep", ms: 8000 },
  ];
  await setGoalAndPlan("任务 D：后台演示进度", planSlow);
  await startTask("D");
  const D = taskSnap().task_id;
  await selectItem(D, "D", (t) => t.running === false);
  await setPlan(planSlow);
  await clickRun("D", D);
  await setGoalAndPlan("任务 E：占满并发上限", planSlow);
  await startTask("E");
  const E = taskSnap().task_id;
  await selectItem(E, "E", (t) => t.running === false);
  await setPlan(planSlow);
  await clickRun("E", E);

  await until("D/E 并行运行在 1/2 · sleep 且显示并发上限", () => {
    const t = taskSnap();
    const d = taskById(D);
    const e = taskById(E);
    const sel = taskById(t.task_id);
    const fill = document.querySelector(".task-progress-fill");
    const w = fill ? parseFloat(fill.style.width) || 0 : 0;
    return (
      t.running_count === 2 &&
      d?.executed === 1 &&
      d?.total === 2 &&
      d?.current_op === "sleep" &&
      e?.executed === 1 &&
      e?.total === 2 &&
      e?.current_op === "sleep" &&
      sel?.running === true &&
      sel?.current_op === "sleep" &&
      w >= 50 &&
      text(".task-status-main").includes("运行中 2/2") &&
      text(".task-status-main").includes("已达并发上限") &&
      idle()
    );
  }, 25000, 80);

  // 「只看运行中」 with two running → exactly D & E
  const toggle2 = await until("只看运行中开关 2", () => document.querySelector('.dock [data-action="task-filter-running"]'));
  toggle2.click();
  await until("只看运行中 → 2 行（D/E）", () => wraps().length === 2 && !!rowBtn(D) && !!rowBtn(E) && !rowBtn(A), 5000);
  toggle2.click();
  await until("关闭后 4 行", () => wraps().length === 4, 5000);

  // select D so the screenshot shows its 50 % progress bar under the list
  (await until("D 行按钮", () => rowBtn(D))).click();
  await until("选中 D 运行中", () => taskSnap().task_id === D && taskSnap().running === true && taskSnap().current_op === "sleep", 6000);
  await sleep(200);

  const dockBody = document.querySelector(".dock-body");
  if (dockBody) dockBody.scrollTop = scrollBottom ? dockBody.scrollHeight : 0;
  await sleep(150);

  return {
    ok: true,
    steps,
    A,
    B,
    C,
    D,
    E,
    capState,
    doneRows,
    cRow,
    renamedA: newGoalA,
    renamedB: newGoalB,
    final: {
      items: wraps().length,
      running_count: taskSnap().running_count,
      max_running: taskSnap().max_running,
      selected: taskSnap().task_id,
      selected_running: taskSnap().running,
      selected_progress: `${taskSnap().executed}/${taskSnap().total} · ${taskSnap().current_op}`,
      status_main: text(".task-status-main"),
      progress_text: text(".task-progress-text"),
      rows: wraps().map((w) => (w.textContent || "").replace(/\s+/g, " ").trim()),
      tasks: taskSnap().tasks,
    },
  };
})();