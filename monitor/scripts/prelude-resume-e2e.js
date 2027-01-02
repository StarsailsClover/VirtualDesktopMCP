// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 31: renderer-side E2E prelude for per-step resume from a saved plan.
// Drives the real DOM only (no direct IPC):
//   task tab → fill goal + 7-step plan → 开始任务 → 运行计划 → 7/7 ok → wait
//   until the finished run is persisted with its plan → click 计划 N 步 →
//   7 step rows with enabled 从此步 buttons → click 从此步 on step 6 → the
//   ORIGINAL task runs only the 2-step suffix (2/2 ok) → a second history entry
//   is saved with the full 7-step plan → composer shows the restored goal/plan.
//
// Globals injected by scripts/smoke.mjs: window.__VDMCP_SMOKE_PRELUDE_OPTS__ = { target, mode }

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

  const setValue = (el, value) => {
    const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
    setter.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  };

  if (!opts.target) throw new Error("prelude: opts.target 为空");

  // 0. 固定主题（系统偏好随机器而异，localStorage 跨运行共享）。
  const wantTheme = opts.mode === "dark" ? "dark" : "light";
  if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
    document.querySelector('[data-action="theme"]').click();
    await sleep(300);
    steps.push(`theme:${wantTheme}`);
  }

  // 1. 切到「任务」标签。
  const taskTab = await until("任务标签", () => document.querySelector('.dock [data-action="tab-task"]'));
  taskTab.click();
  steps.push("tab:task");
  await sleep(250);

  // 2. 填目标与 7 步计划（与 Alpha 31 verify 的 RESUME_* 常量保持一致）。
  //    第 5 步点击一次 Increment（Count → 1），第 6 步只读断言 Count: 1，
  //    第 7 步是无副作用的 scan——因此首轮 7/7 之后计数仍是 1，从第 6 步续跑
  //    剩下的 2 步（expect Count: 1 → scan）可以原样全部通过。
  const goal = "E2E：历史续跑：从第 6 步继续探针计划";
  const plan = [
    { op: "launch", path: opts.target },
    { op: "windows" },
    { op: "scan" },
    { op: "find", query: "Increment" },
    { op: "act", query: "Increment", action: "invoke" },
    { op: "expect", kind: "text", text: "Count: 1" },
    { op: "scan" },
  ];
  const resumeIndex = 5; // 0-based → 第 6 步
  const resumeCount = plan.length - resumeIndex;
  const goalEl = await until("任务目标输入框", () => document.getElementById("vdmcp-task-goal"));
  setValue(goalEl, goal);
  const planEl = await until("任务计划输入框", () => document.getElementById("vdmcp-task-plan"));
  setValue(planEl, JSON.stringify(plan, null, 2));
  await sleep(150);

  // 3. 开始任务 → 首次运行 7/7。
  const startBtn = await until("开始任务按钮可用", () => {
    const b = document.querySelector('.dock [data-action="task-start"]');
    return b && !b.disabled ? b : null;
  });
  startBtn.click();
  steps.push("click:task-start");
  await until(
    "任务已创建",
    () => {
      const t = snapshot().task;
      return t && t.task_id && t.desktop && idle();
    },
    30000,
  );
  await sleep(300);
  steps.push("task-started");
  const firstTask = snapshot().task?.task_id || "";
  const firstDesktop = snapshot().task?.desktop || "";

  const runBtn = await until("运行计划按钮可用", () => {
    const b = document.querySelector('.dock [data-action="task-run"]');
    return b && !b.disabled ? b : null;
  });
  runBtn.click();
  steps.push("click:task-run");
  await until(
    "首次计划执行完成",
    () => {
      const t = snapshot().task;
      return t && t.last_run && t.last_run.executed === plan.length && t.last_run.total === plan.length && t.last_run.ok === true && idle();
    },
    60000,
    150,
  );
  await sleep(300);
  const firstRun = snapshot().task?.last_run || { executed: 0, total: 0, ok: false };
  steps.push(`task-run:${firstRun.executed}/${firstRun.total}:${firstRun.ok ? "ok" : "failed"}`);

  // 4. 等这次运行写入历史（带计划 → 「计划 N 步」按钮出现）。
  const planToggle = await until(
    "历史记录已保存（计划可展开）",
    () => {
      const t = snapshot().task;
      const row = t && Array.isArray(t.history) ? t.history.find((h) => h.has_plan && h.plan_steps === plan.length) : null;
      const btn = document.querySelector('.task-history-row [data-action="task-history-steps"]');
      return t && t.history_count >= 1 && row && btn && idle() ? btn : null;
    },
    30000,
    150,
  );
  await sleep(200);
  steps.push("history-recorded");

  // 5. 展开保存的计划：7 个步骤行 + 7 个可用的「从此步」按钮。
  planToggle.click();
  steps.push("click:history-steps");
  await until(
    "计划步骤已展开",
    () => {
      const rows = document.querySelectorAll(".task-history-plan .task-history-step");
      const buttons = document.querySelectorAll('.task-history-plan [data-action="task-history-resume"]');
      const enabled = document.querySelectorAll('.task-history-plan [data-action="task-history-resume"]:not([disabled])');
      return rows.length === plan.length && buttons.length === plan.length && enabled.length === plan.length && idle();
    },
    15000,
  );
  await sleep(200);
  const stepRows = Array.from(document.querySelectorAll(".task-history-plan .task-history-step"));
  const stepOps = stepRows.map((el) => el.getAttribute("data-step-op") || "");
  const stepTexts = stepRows.map((el) => (el.querySelector(".task-history-step-text")?.textContent || "").trim());
  const resumeButtons = document.querySelectorAll('.task-history-plan [data-action="task-history-resume"]').length;
  const resumeEnabled = document.querySelectorAll('.task-history-plan [data-action="task-history-resume"]:not([disabled])').length;
  steps.push("steps-expanded");

  // 6. 点击第 6 步的「从此步」：原任务（同 task_id / 同桌面）只跑剩余 2 步。
  const resumeBtn = document.querySelector(`.task-history-plan [data-action="task-history-resume"][data-step-index="${resumeIndex}"]`);
  if (!resumeBtn) throw new Error("找不到第 6 步的「从此步」按钮");
  resumeBtn.click();
  steps.push("click:history-resume");
  await until(
    "续跑完成（原任务 2/2）",
    () => {
      const t = snapshot().task;
      return (
        t &&
        t.task_id === firstTask &&
        t.last_run &&
        t.last_run.executed === resumeCount &&
        t.last_run.total === resumeCount &&
        t.last_run.ok === true &&
        idle()
      );
    },
    60000,
    150,
  );
  await sleep(300);
  const resumedRun = snapshot().task?.last_run || { executed: 0, total: 0, ok: false };
  steps.push(`resume:${resumedRun.executed}/${resumedRun.total}:${resumedRun.ok ? "ok" : "failed"}`);
  const resumedTask = snapshot().task?.task_id || "";
  const resumedDesktop = snapshot().task?.desktop || "";

  // 7. 等续跑也写入历史：两条记录都带完整 7 步计划，其中一条是 2/2 的续跑。
  await until(
    "续跑已写入历史",
    () => {
      const t = snapshot().task;
      const rows = t && Array.isArray(t.history) ? t.history.filter((h) => h.has_plan && h.plan_steps === plan.length) : [];
      const second = rows.some((h) => h.executed === resumeCount && h.total === resumeCount && h.task_id === firstTask);
      return t && t.history_count >= 2 && rows.length >= 2 && second && idle();
    },
    30000,
    150,
  );
  await sleep(200);
  steps.push("history-recorded-2");

  // 8. 确认输入框恢复为目标与完整 7 步计划，并读回 last_resume 等事实。
  const goalEl2 = document.getElementById("vdmcp-task-goal");
  const planEl2 = document.getElementById("vdmcp-task-plan");
  const goalValue = goalEl2 ? goalEl2.value : "";
  let planRestored = false;
  try {
    planRestored = JSON.stringify(JSON.parse(planEl2 ? planEl2.value : "")) === JSON.stringify(plan);
  } catch {
    planRestored = false;
  }
  const goalRestored = goalValue === goal;
  const planSteps = Array.isArray(plan) ? plan.length : 0;
  const snap = snapshot();
  const lastResume = snap.task?.last_resume ?? null;
  const tasksLen = Array.isArray(snap.tasks) ? snap.tasks.length : -1;

  // 9. 把 dock 滚到历史面板，让截图看到两条历史、展开的步骤列表与「从此步」按钮。
  const dockBody = document.querySelector(".dock-body");
  const panel = document.querySelector(".task-history-panel");
  if (dockBody && panel) {
    const delta = panel.getBoundingClientRect().top - dockBody.getBoundingClientRect().top;
    dockBody.scrollTop = Math.max(0, dockBody.scrollTop + delta - 8);
  }
  await sleep(300);

  return {
    ok: true,
    steps,
    firstTask,
    firstDesktop,
    resumedTask,
    resumedDesktop,
    goal,
    goalValue,
    goalRestored,
    planRestored,
    planSteps,
    resumeIndex,
    resumeCount,
    stepOps,
    stepTexts,
    resumeButtons,
    resumeEnabled,
    lastResume,
    tasksLen,
    state: snapshot(),
  };
})();
