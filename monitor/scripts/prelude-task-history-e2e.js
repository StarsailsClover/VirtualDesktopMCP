// SPDX-License-Identifier: AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 16/17/18 renderer-side E2E prelude for the persisted task history.
// (Alpha 18 adds, in --mode verify only, the JSON / CSV export buttons and
// checks that the exported files exist with all rows — independent of the
// active list filter.)
//
// The smoke harness runs this prelude in several separate processes that all
// share one `VDMCP_MONITOR_HISTORY_FILE`:
//
//   --mode record      task A runs a green plan (launch + sleep + scan) and task B
//                      runs a failing plan (launch + expect missing text). The
//                      finished runs are recorded automatically: two history
//                      rows appear newest first — 「历史 B：失败的计划」 with
//                      「失败 · 第 2 步 expect」 and 「历史 A：通过的计划」 with
//                      「完成 3/3」. 刷新状态 and extra polling add no duplicates.
//   --mode verify      (fresh process, fresh harness, zero live tasks) the two
//                      rows come back from disk; the failed row carries the
//                      failing step's error message; rows are grouped by local
//                      day (今天); state filter failed → only B, completed →
//                      only A, all → both; text filter 「历史 A」 → only A and
//                      the error text → only B; collapse / expand works.
//   --mode verify-dark same checks in the dark theme.
//   --mode clear       fresh process: rows still there → 清空 → count 0, panel
//                      gone, main-process store reports an empty list.
//
// Globals injected by scripts/smoke.mjs: window.__VDMCP_SMOKE_PRELUDE_OPTS__ = { target, mode }

(async () => {
  const opts = window.__VDMCP_SMOKE_PRELUDE_OPTS__ || {};
  const mode = String(opts.mode || "record");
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
  const rows = () => [...document.querySelectorAll(".dock .task-history-row")];
  const rowTexts = () => rows().map((r) => (r.textContent ?? "").replace(/\s+/g, " ").trim());
  const historyTitles = () => (taskSnap().history || []).map((h) => `${h.task_id}|${h.goal}|${h.state}`);
  const dayTexts = () => [...document.querySelectorAll(".dock .task-history-day")].map((d) => (d.textContent ?? "").trim());
  const errorTexts = () => [...document.querySelectorAll(".dock .task-history-error")].map((d) => (d.textContent ?? "").trim());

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

  const setStateFilter = async (value) => {
    const el = await until("状态筛选下拉框", () => document.getElementById("vdmcp-task-filter-state"));
    setSelect(el, value);
    await until(`状态筛选生效 ${value}`, () => taskSnap().filter_state === value);
    await sleep(150);
  };

  const setTextFilter = async (value) => {
    const el = await until("文本过滤输入框", () => document.getElementById("vdmcp-task-filter"));
    setValue(el, value);
    await until(`文本过滤生效 ${JSON.stringify(value)}`, () => taskSnap().filter === value);
    await sleep(150);
  };

  if (!opts.target) throw new Error("prelude: opts.target 为空");
  const wantTheme = mode.includes("dark") ? "dark" : "light";
  if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
    document.querySelector('[data-action="theme"]').click();
    await sleep(300);
  }

  const taskTab = await until("任务标签", () => document.querySelector('.dock [data-action="tab-task"]'));
  taskTab.click();
  await sleep(250);

  // ── record ──────────────────────────────────────────────────────────
  if (mode === "record") {
    const planA = [{ op: "launch", path: opts.target }, { op: "sleep", ms: 700 }, { op: "scan" }];
    const planFail = [{ op: "launch", path: opts.target }, { op: "expect", kind: "text", text: "Alpha16-不存在的控件文本" }];

    await setGoalAndPlan("历史 A：通过的计划", planA);
    await startTask("A");
    const A = taskSnap().task_id;
    await clickRun("A", A);
    await until("A 完成并记入历史（1 条 · 完成 3/3）", () => {
      const t = taskSnap();
      return (
        t.history_count === 1 &&
        rows().length === 1 &&
        !taskSnap().running &&
        rowTexts()[0].includes("历史 A：通过的计划") &&
        rowTexts()[0].includes("完成 3/3")
      );
    }, 30000);
    const afterA = { count: taskSnap().history_count, rows: rowTexts(), history: historyTitles() };
    steps.push("record:A:完成 3/3");

    // repeated refresh must not duplicate the run
    await sleep(700);
    btn("task-status").click();
    await sleep(800);
    if (taskSnap().history_count !== 1 || rows().length !== 1) throw new Error(`A 刷新后历史重复：${JSON.stringify(rowTexts())}`);

    await setGoalAndPlan("历史 B：失败的计划", planFail);
    await startTask("B");
    const B = taskSnap().task_id;
    await clickRun("B", B);
    await until("B 失败并记入历史（2 条 · 失败 · 第 2 步 expect）", () => {
      const t = taskSnap();
      const rs = rowTexts();
      return (
        t.history_count === 2 &&
        rows().length === 2 &&
        rs[0].includes("历史 B：失败的计划") &&
        rs[0].includes("失败 · 第 2 步 expect") &&
        rs[0].includes("no control shows text") &&
        rs[1].includes("历史 A：通过的计划") &&
        rs[1].includes("完成 3/3") &&
        dayTexts().includes("今天") &&
        errorTexts().length === 1
      );
    }, 30000);
    const afterB = { count: taskSnap().history_count, rows: rowTexts(), history: historyTitles(), days: dayTexts(), errors: errorTexts() };
    steps.push("record:B:失败 · 第 2 步 expect + 原因 + 今天");

    await sleep(900);
    btn("task-status").click();
    await sleep(800);
    if (taskSnap().history_count !== 2 || rows().length !== 2) throw new Error(`B 刷新后历史重复：${JSON.stringify(rowTexts())}`);

    return {
      ok: true,
      phase: "record",
      A,
      B,
      afterA,
      afterB,
      count: taskSnap().history_count,
      rows: rowTexts(),
      history: historyTitles(),
      days: dayTexts(),
      errors: errorTexts(),
      steps: steps.length,
    };
  }

  // ── verify / verify-dark / clear ────────────────────────────────────
  const openList = async () => {
    await until("历史记录区（2 条，来自磁盘）", () => {
      const t = taskSnap();
      const rs = rowTexts();
      return (
        t.history_count === 2 &&
        rows().length === 2 &&
        rs[0].includes("历史 B：失败的计划") &&
        rs[0].includes("失败 · 第 2 步 expect") &&
        rs[0].includes("no control shows text") &&
        rs[1].includes("历史 A：通过的计划") &&
        rs[1].includes("完成 3/3") &&
        dayTexts().includes("今天") &&
        errorTexts().length === 1
      );
    }, 20000);
    if (document.querySelectorAll(".task-item-wrap").length !== 0) {
      throw new Error("新进程里不应再有存活的 Harness 任务行");
    }
    if (!text(".task-history-head").includes("历史记录")) throw new Error("历史区标题缺失");
  };

  await openList();
  const restored = { count: taskSnap().history_count, rows: rowTexts(), history: historyTitles(), days: dayTexts(), errors: errorTexts() };
  steps.push("verify:restored:2");

  if (mode === "clear") {
    (await until("清空按钮", () => btn("task-history-clear"))).click();
    steps.push("click:history-clear");
    await until("历史已清空", () => taskSnap().history_count === 0 && rows().length === 0 && !document.querySelector(".task-history-panel"));
    const listed = await window.vdmcp.history.list();
    if (!listed.ok || (listed.entries || []).length !== 0) throw new Error(`清空后存储仍有记录：${JSON.stringify(listed)}`);
    return { ok: true, phase: "clear", restored, after: { count: taskSnap().history_count, listed: (listed.entries || []).length }, rows: rowTexts(), steps: steps.length };
  }

  // filters on restored history (no live tasks exist in this process)
  await setStateFilter("failed");
  await until("状态=失败 → 仅历史 B", () => rows().length === 1 && rowTexts()[0].includes("历史 B：失败的计划"));
  const failed = rowTexts();
  steps.push("verify:filter:failed");

  await setStateFilter("completed");
  await until("状态=已完成 → 仅历史 A", () => rows().length === 1 && rowTexts()[0].includes("历史 A：通过的计划"));
  const completed = rowTexts();
  steps.push("verify:filter:completed");

  await setStateFilter("all");
  await setTextFilter("历史 A");
  await until("文本过滤 历史 A → 仅 A", () => rows().length === 1 && rowTexts()[0].includes("历史 A：通过的计划"));
  steps.push("verify:filter:text");

  // Alpha 17: the text filter also matches the failing step's error message.
  await setTextFilter("no control shows text");
  await until("文本过滤失败原因 → 仅 B", () => rows().length === 1 && rowTexts()[0].includes("历史 B：失败的计划"));
  steps.push("verify:filter:error-text");

  // Alpha 18: 导出 JSON / 导出 CSV export the WHOLE store (2 entries) even
  // while a filter is showing only 1 row; both write files via main-process IPC
  // and show the exported filename inline. The outer E2E checks the files.
  let exported = null;
  if (mode === "verify") {
    const noteText = () => text(".dock .task-history-export-note");
    for (const [format, ext, action] of [
      ["json", ".json", "task-history-export-json"],
      ["csv", ".csv", "task-history-export-csv"],
    ]) {
      const b = await until(`导出 ${format.toUpperCase()} 按钮`, () => {
        const el = btn(action);
        return el && !el.disabled ? el : null;
      });
      b.click();
      steps.push(`click:history-export-${format}`);
      await until(`${format.toUpperCase()} 导出完成提示`, () => {
        const t = taskSnap();
        const note = noteText();
        return (
          t.history_export &&
          t.history_export.format === format &&
          t.history_export.count === 2 &&
          typeof t.history_export.path === "string" &&
          t.history_export.path.toLowerCase().endsWith(ext) &&
          note.includes("已导出") &&
          note.includes(ext) &&
          note.includes("2 条")
        );
      }, 10000);
      if (!exported) exported = {};
      exported[format] = { ...taskSnap().history_export };
    }
    if (rows().length !== 1) throw new Error("导出后筛选状态不应被改变（应仍只显示 1 行）");
  }

  await setTextFilter("");
  await until("文本过滤清空 → 2 条", () => rows().length === 2);
  await setStateFilter("all");

  // collapse / expand
  const toggle = await until("折叠按钮", () => btn("task-history-toggle"));
  toggle.click();
  await until("历史区已折叠", () => taskSnap().history_open === false && !document.querySelector(".task-history-list"));
  toggle.click();
  await until("历史区重新展开", () => taskSnap().history_open === true && rows().length === 2);
  steps.push("verify:collapse-expand");

  return {
    ok: true,
    phase: mode,
    restored,
    failed,
    completed,
    exported,
    final: {
      count: taskSnap().history_count,
      rows: rowTexts(),
      history: historyTitles(),
      days: dayTexts(),
      errors: errorTexts(),
      open: taskSnap().history_open,
    },
    steps: steps.length,
  };
})();