// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Renderer-side E2E prelude for the Alpha 6 task-console branches that the main
// prelude (prelude-task-e2e.js) does not reach:
//   A. failure branch   — 运行计划 whose `expect` fails → runline "is-err",
//                         error banner "计划在第 N 步（op）失败…", cursor at N;
//   B. exhausted plan   — 下一步 beyond the plan → "计划已经执行完毕，没有下一步";
//   C. status recovery  — the renderer is reloaded (React state lost, the
//                         main-process harness keeps the task) → 刷新状态 with
//                         no task id adopts the first open task from the list;
//   D. single-step      — 下一步 executes plan[cursor] three times on a fresh
//                         task, then 任务截屏 shows Count: 1.
// It only clicks real DOM elements — no direct IPC calls.
//
// Phase 1 ends by returning { reload: { delay } }; main.cjs reloads the window
// and re-runs this prelude, which sees the sessionStorage marker and runs phase 2.

(async () => {
  const opts = window.__VDMCP_SMOKE_PRELUDE_OPTS__ || {};
  const steps = [];
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

  const until = async (label, fn, timeout = 25000, step = 120) => {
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
      await sleep(step);
    }
  };

  const snapshot = () => (window.__VDMCP_SMOKE__ ? window.__VDMCP_SMOKE__() : {});
  const idle = () => !document.querySelector(".spin");
  const btn = (action) => document.querySelector(`.dock [data-action="${action}"]`);
  const enabledBtn = (action) =>
    until(`${action} 按钮可用`, () => {
      const b = btn(action);
      return b && !b.disabled ? b : null;
    });
  const text = (sel) => (document.querySelector(sel)?.textContent ?? "").replace(/\s+/g, " ").trim();

  const setValue = (el, value) => {
    const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
    setter.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  };

  if (!opts.target) throw new Error("prelude: opts.target 为空");

  const wantTheme = opts.mode === "dark" ? "dark" : "light";
  const ensureTheme = async () => {
    if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
      document.querySelector('[data-action="theme"]').click();
      await sleep(300);
      steps.push(`theme:${wantTheme}`);
    }
  };

  const openTaskTab = async () => {
    const taskTab = await until("任务标签", () => document.querySelector('.dock [data-action="tab-task"]'));
    taskTab.click();
    steps.push("tab:task");
    await sleep(250);
  };

  const PHASE_KEY = "vdmcp.smoke.branches.phase";
  const EXPECT_KEY = "vdmcp.smoke.branches.expect";

  // ───────────────────────── phase 1: failure branches ─────────────────────────
  if (sessionStorage.getItem(PHASE_KEY) !== "2") {
    sessionStorage.removeItem(PHASE_KEY);
    sessionStorage.removeItem(EXPECT_KEY);
    await ensureTheme();
    await openTaskTab();

    setValue(await until("任务目标输入框", () => document.getElementById("vdmcp-task-goal")), "E2E：失败分支与刷新恢复");
    // The probe starts at Count: 0; one invoke makes it Count: 1, so expecting
    // "Count: 2" fails at step #4 (index 3).
    const failingPlan = [
      { op: "launch", path: opts.target },
      { op: "scan" },
      { op: "act", query: "Increment", action: "invoke" },
      { op: "expect", kind: "text", text: "Count: 2" },
    ];
    setValue(await until("任务计划输入框", () => document.getElementById("vdmcp-task-plan")), JSON.stringify(failingPlan, null, 2));
    await sleep(150);

    (await enabledBtn("task-start")).click();
    steps.push("click:task-start");
    await until("任务已创建", () => {
      const t = snapshot().task;
      return t && t.task_id && t.desktop && idle();
    }, 30000);
    await sleep(300);
    const started = snapshot().task;
    steps.push("task-started");

    (await enabledBtn("task-run")).click();
    steps.push("click:task-run");
    await until("失败计划执行结束", () => {
      const t = snapshot().task;
      return t && t.last_run && idle();
    }, 60000, 150);
    await sleep(400);
    const run = snapshot().task?.last_run || null;
    const runlineErr = text(".task-runline.is-err");
    const errorAfterRun = text(".task-error");
    if (!run || run.ok !== false || run.executed !== 4 || run.total !== 4) {
      throw new Error(`失败分支断言失败：last_run=${JSON.stringify(run)}`);
    }
    if (!runlineErr.includes("#4/4") || !runlineErr.includes("expect")) {
      throw new Error(`失败分支 runline 断言失败：${runlineErr}`);
    }
    if (!errorAfterRun.includes("第 4 步（expect）失败")) {
      throw new Error(`失败分支错误条断言失败：${errorAfterRun}`);
    }
    if (snapshot().task?.cursor !== 4) throw new Error(`失败分支 cursor 断言失败：${snapshot().task?.cursor}`);
    steps.push("task-run:failed-at-4");

    // B. 下一步 after the plan is exhausted → error, cursor unchanged.
    (await enabledBtn("task-step")).click();
    steps.push("click:task-step-exhausted");
    await until("计划耗尽提示", () => text(".task-error").includes("计划已经执行完毕"), 8000);
    await sleep(250);
    const exhaustedError = text(".task-error");
    const cursorAfterExhausted = snapshot().task?.cursor;
    if (cursorAfterExhausted !== 4) throw new Error(`耗尽后 cursor 断言失败：${cursorAfterExhausted}`);
    steps.push("task-step:exhausted");

    sessionStorage.setItem(EXPECT_KEY, JSON.stringify({ task_id: started.task_id, desktop: started.desktop }));
    sessionStorage.setItem(PHASE_KEY, "2");
    return {
      ok: true,
      phase: 1,
      steps,
      runlineErr,
      errorAfterRun,
      exhaustedError,
      cursorAfterExhausted,
      reload: { delay: 1400 },
    };
  }

  // ───────────────── phase 2: reload → status recovery → single-step ─────────────────
  await ensureTheme();
  await openTaskTab();
  const expected = JSON.parse(sessionStorage.getItem(EXPECT_KEY) || "{}");
  sessionStorage.removeItem(PHASE_KEY);
  sessionStorage.removeItem(EXPECT_KEY);

  // C. No task id held after the reload; 刷新状态 must adopt the first open task.
  (await enabledBtn("task-status")).click();
  steps.push("click:task-status");
  await until("刷新恢复任务", () => {
    const t = snapshot().task;
    return t && t.task_id && t.step_count >= 4 && idle();
  }, 15000);
  await sleep(300);
  let recovered;
  try {
    recovered = await until("恢复后的历史行", () => {
      const rows = document.querySelectorAll(".task-hist-row");
      if (rows.length < 4) return null;
      const t = snapshot().task;
      return t.task_id && t.step_count === 4 && t.ok_count === 3 && t.failed_count === 1 && t ? { ...t } : null;
    }, 8000);
  } catch (err) {
    throw new Error(`刷新恢复断言失败：${JSON.stringify(snapshot().task)}`);
  }
  if (recovered.task_id !== expected.task_id || recovered.desktop !== expected.desktop) {
    throw new Error(`刷新恢复的任务不一致：期望 ${JSON.stringify(expected)}，实际 ${JSON.stringify(recovered)}`);
  }
  const recoveredStatus = text(".task-status");
  const histRows = [...document.querySelectorAll(".task-hist-row")].map((r) => r.textContent.replace(/\s+/g, " ").trim());
  if (histRows.length !== 4 || !histRows[3].includes("expect")) {
    throw new Error(`刷新恢复的历史断言失败：${JSON.stringify(histRows)}`);
  }
  steps.push("task-status:recovered");

  // Close the recovered task, then start a fresh one for the single-step path.
  (await enabledBtn("task-close")).click();
  steps.push("click:task-close");
  await until("任务已关闭", () => snapshot().task?.task_id === null && idle(), 20000);
  await sleep(250);
  steps.push("task-closed");

  setValue(await until("任务目标输入框", () => document.getElementById("vdmcp-task-goal")), "E2E：下一步单步执行");
  const stepPlan = [
    { op: "launch", path: opts.target },
    { op: "scan" },
    { op: "act", query: "Increment", action: "invoke" },
  ];
  setValue(await until("任务计划输入框", () => document.getElementById("vdmcp-task-plan")), JSON.stringify(stepPlan, null, 2));
  await sleep(150);

  (await enabledBtn("task-start")).click();
  steps.push("click:task-start-2");
  await until("第二个任务已创建", () => {
    const t = snapshot().task;
    return t && t.task_id && t.desktop && idle();
  }, 30000);
  await sleep(300);
  steps.push("task-started-2");

  // D. 下一步 ×3.
  const stepLines = [];
  for (let i = 1; i <= 3; i += 1) {
    (await enabledBtn("task-step")).click();
    steps.push(`click:task-step-${i}`);
    await until(`第 ${i} 步完成`, () => snapshot().task?.cursor === i && idle(), 30000);
    await sleep(350);
    const line = text(".task-runline");
    if (!line.includes(`上一步 #${i}`) || !line.includes("成功")) {
      throw new Error(`单步 #${i} runline 断言失败：${line}`);
    }
    stepLines.push(line);
    steps.push(`task-step:${i}`);
  }
  const finalError = text(".task-error");
  if (finalError) throw new Error(`单步后不应有错误条：${finalError}`);

  (await enabledBtn("task-shot")).click();
  steps.push("click:task-shot");
  await until("任务截屏出现", () => {
    const t = snapshot().task;
    return t && t.shot && t.shot.width > 0 && idle();
  }, 20000);
  await sleep(300);
  steps.push("task-shot");

  // Scroll the dock so the verdict, screenshot and history are in view.
  const dockBody = document.querySelector(".dock-body");
  const runlineEl = document.querySelector(".task-runline");
  if (dockBody && runlineEl) {
    const delta = runlineEl.getBoundingClientRect().top - dockBody.getBoundingClientRect().top;
    dockBody.scrollTop = Math.max(0, dockBody.scrollTop + delta - 10);
  }
  await sleep(250);

  return {
    ok: true,
    phase: 2,
    steps,
    recovered,
    recoveredStatus,
    histRows,
    stepLines,
    finalRunline: text(".task-runline"),
    state: snapshot(),
  };
})();