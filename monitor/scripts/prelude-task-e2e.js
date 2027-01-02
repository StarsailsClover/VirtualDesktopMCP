// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Renderer-side E2E prelude for the Alpha 6 task console. Executed inside the
// real Electron renderer by `electron/main.cjs`. It only clicks real DOM
// elements — no direct IPC calls — so every step goes through
// React → preload → IPC → vdmcp-harness → vdmcp-mcp → private Windows desktop.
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

  // 0. 固定主题（系统偏好随机器而异）。
  const wantTheme = opts.mode === "dark" ? "dark" : "light";
  if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
    document.querySelector('[data-action="theme"]').click();
    await sleep(300);
    steps.push(`theme:${wantTheme}`);
  }

  // 1. 切到「任务」标签（内嵌 Harness 的任务台）。
  const taskTab = await until("任务标签", () => document.querySelector('.dock [data-action="tab-task"]'));
  taskTab.click();
  steps.push("tab:task");
  await sleep(250);

  // 2. 填目标与 JSON 计划（只输入文本，随后点真实按钮）。
  const goalEl = await until("任务目标输入框", () => document.getElementById("vdmcp-task-goal"));
  setValue(goalEl, "E2E：启动探针，点击 Increment 并确认 Count: 1");
  const plan = [
    { op: "launch", path: opts.target },
    { op: "windows" },
    { op: "scan" },
    { op: "find", query: "Increment" },
    { op: "act", query: "Increment", action: "invoke" },
    { op: "expect", kind: "text", text: "Count: 1" },
  ];
  const planEl = await until("任务计划输入框", () => document.getElementById("vdmcp-task-plan"));
  const planPlaceholder = planEl.getAttribute("placeholder") || "";
  setValue(planEl, JSON.stringify(plan, null, 2));
  await sleep(150);

  // 3. 开始任务：Harness 新建任务与私有桌面。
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

  // 4. 运行计划：Harness 逐步调用 vdmcp-mcp。
  const runBtn = await until("运行计划按钮可用", () => {
    const b = document.querySelector('.dock [data-action="task-run"]');
    return b && !b.disabled ? b : null;
  });
  runBtn.click();
  steps.push("click:task-run");
  await until(
    "任务计划执行完成",
    () => {
      const t = snapshot().task;
      return t && t.last_run && idle();
    },
    60000,
    150,
  );
  await sleep(400);
  const run = snapshot().task?.last_run || { executed: 0, total: 0, ok: false };
  steps.push(`task-run:${run.executed}/${run.total}:${run.ok ? "ok" : "failed"}`);

  // 5. 任务截屏：由 Harness 的 vd_task_screenshot 返回 PNG。
  const shotBtn = await until("任务截屏按钮可用", () => {
    const b = document.querySelector('.dock [data-action="task-shot"]');
    return b && !b.disabled ? b : null;
  });
  shotBtn.click();
  steps.push("click:task-shot");
  await until(
    "任务截屏出现",
    () => {
      const t = snapshot().task;
      return t && t.shot && t.shot.width > 0 && idle();
    },
    20000,
  );
  await sleep(300);
  steps.push("task-shot");

  // 6. 任务台自带的预览已在任务面板里；把 dock 滚到结果区，方便截图看清
  //    运行结论、任务截屏与步骤历史。（Harness 的任务桌面由内嵌 vdmcp-mcp
  //    进程持有，监视台自身会话看不到，所以主舞台不切到该桌面。）
  const dockBody = document.querySelector(".dock-body");
  const runlineEl = document.querySelector(".task-runline");
  if (dockBody && runlineEl) {
    const delta = runlineEl.getBoundingClientRect().top - dockBody.getBoundingClientRect().top;
    dockBody.scrollTop = Math.max(0, dockBody.scrollTop + delta - 10);
  }
  await sleep(250);

  const runline = document.querySelector(".task-runline")?.textContent ?? "";

  // 7. 深色：切到「活动」标签，展示任务台写入的操作日志。
  if (opts.mode === "dark") {
    document.querySelector('.dock [data-action="tab-activity"]').click();
    await sleep(350);
    steps.push("tab:activity");
  }

  const copy = { planPlaceholder, startTitle: startBtn.getAttribute("title") || "" };
  return { ok: true, steps, runline, copy, state: snapshot() };
})();