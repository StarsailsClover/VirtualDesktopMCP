// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 30: renderer-side E2E prelude for persisted-history rerun. Drives the
// real DOM only (no direct IPC):
//   task tab → fill goal + 6-step plan → 开始任务 → 运行计划 → wait until the
//   finished run is persisted WITH its plan (enabled 重跑 button) → click 重跑
//   → wait for the fresh task to finish 6/6 → wait for the second history row
//   → confirm the composer shows the restored goal + plan.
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

  // 2. 填目标与计划（与 Alpha 30 verify 的 RERUN_GOAL 保持一致）。
  const goal = "E2E：历史重跑：启动探针并确认 Count: 1";
  const plan = [
    { op: "launch", path: opts.target },
    { op: "windows" },
    { op: "scan" },
    { op: "find", query: "Increment" },
    { op: "act", query: "Increment", action: "invoke" },
    { op: "expect", kind: "text", text: "Count: 1" },
  ];
  const goalEl = await until("任务目标输入框", () => document.getElementById("vdmcp-task-goal"));
  setValue(goalEl, goal);
  const planEl = await until("任务计划输入框", () => document.getElementById("vdmcp-task-plan"));
  setValue(planEl, JSON.stringify(plan, null, 2));
  await sleep(150);

  // 3. 开始任务 → 首次运行 6/6。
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
      return t && t.last_run && idle();
    },
    60000,
    150,
  );
  await sleep(300);
  const firstRun = snapshot().task?.last_run || { executed: 0, total: 0, ok: false };
  steps.push(`task-run:${firstRun.executed}/${firstRun.total}:${firstRun.ok ? "ok" : "failed"}`);
  const firstTask = snapshot().task?.task_id || "";

  // 4. 等这次运行写入持久化历史（带计划 → 「重跑」可用）。
  const rerunBtn = await until(
    "历史记录已保存（重跑可用）",
    () => {
      const t = snapshot().task;
      const row = t && Array.isArray(t.history) ? t.history.find((h) => h.has_plan && h.plan_steps === plan.length) : null;
      const btn = document.querySelector('.task-history-row [data-action="task-history-rerun"]:not([disabled])');
      return t && t.history_count >= 1 && row && btn && idle() ? btn : null;
    },
    30000,
    150,
  );
  await sleep(200);
  steps.push("history-recorded");

  // 5. 点击历史行的「重跑」。
  rerunBtn.click();
  steps.push("click:history-rerun");
  await until(
    "重跑任务完成",
    () => {
      const t = snapshot().task;
      return (
        t &&
        t.task_id &&
        t.task_id !== firstTask &&
        t.last_run &&
        t.last_run.executed === plan.length &&
        t.last_run.total === plan.length &&
        t.last_run.ok === true &&
        idle()
      );
    },
    60000,
    150,
  );
  await sleep(300);
  const rerunRun = snapshot().task?.last_run || { executed: 0, total: 0, ok: false };
  steps.push(`rerun:${rerunRun.executed}/${rerunRun.total}:${rerunRun.ok ? "ok" : "failed"}`);
  const rerunTask = snapshot().task?.task_id || "";

  // 6. 等重跑任务也写入历史：两条记录都带 6 步计划。
  await until(
    "第二次运行已写入历史",
    () => {
      const t = snapshot().task;
      const rows = t && Array.isArray(t.history) ? t.history.filter((h) => h.has_plan && h.plan_steps === plan.length) : [];
      return t && t.history_count >= 2 && rows.length >= 2 && idle();
    },
    30000,
    150,
  );
  await sleep(200);
  steps.push("history-recorded-2");

  // 7. 确认输入框已恢复为目标与同一份计划。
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
  const lastRerun = snapshot().task?.last_rerun ?? null;

  // 8. 把 dock 滚到历史面板，让截图同时看到历史两条记录与「重跑」按钮。
  const dockBody = document.querySelector(".dock-body");
  const panel = document.querySelector(".task-history-panel");
  if (dockBody && panel) {
    const delta = panel.getBoundingClientRect().top - dockBody.getBoundingClientRect().top;
    dockBody.scrollTop = Math.max(0, dockBody.scrollTop + delta - 8);
  }
  await sleep(300);

  return { ok: true, steps, firstTask, rerunTask, goal, goalValue, goalRestored, planRestored, planSteps, lastRerun, state: snapshot() };
})();
