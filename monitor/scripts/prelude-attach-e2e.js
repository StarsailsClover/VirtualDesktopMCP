// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Renderer-side E2E prelude for task-desktop attach + manual takeover (Alpha 7
// flow, Alpha 8 DOM). Executed inside the real Electron renderer by
// `electron/main.cjs`. It only clicks real DOM elements (no direct IPC calls),
// so every step goes through React → preload → IPC → vdmcp-mcp / vdmcp-harness.
//
// Flow: task console (own session) starts a task + runs a 6-step plan on the
// harness desktop → the sidebar lists that task desktop → click 附着 (vd_attach
// from the monitor's OWN session) → stage previews the task window → manual
// takeover from the monitor session: 扫描 → pick Increment (opens the actions
// drawer pre-filled) → 查找 → 调用 → Count: 2 → close the drawer for a clean stage.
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

  // 1. 切到「任务」标签（内嵌 Harness 的任务台；dock 会自动变高）。
  const taskTab = await until("任务标签", () => document.querySelector('.dock [data-action="tab-task"]'));
  taskTab.click();
  steps.push("tab:task");
  await sleep(250);

  // 2. 填目标与 6 步计划：在 Harness 的任务桌面上启动 target 并点一次 Increment（Count: 1）。
  const goalEl = await until("任务目标输入框", () => document.getElementById("vdmcp-task-goal"));
  setValue(goalEl, "E2E：任务桌面启动 vdmcp-target.exe 并点击 Increment（Count: 1），随后由监视台附着接管");
  const plan = [
    { op: "launch", path: opts.target },
    { op: "windows" },
    { op: "scan" },
    { op: "find", query: "Increment" },
    { op: "act", query: "Increment", action: "invoke" },
    { op: "expect", kind: "text", text: "Count: 1" },
  ];
  const planEl = await until("任务计划输入框", () => document.getElementById("vdmcp-task-plan"));
  setValue(planEl, JSON.stringify(plan, null, 2));
  await sleep(150);

  // 3. 开始任务：Harness 新建任务与任务桌面。
  const startBtn = await until("开始任务按钮可用", () => {
    const b = document.querySelector('.dock [data-action="task-start"]');
    return b && !b.disabled ? b : null;
  });
  startBtn.click();
  steps.push("click:task-start");
  const taskDesktop = await until(
    "任务已创建",
    () => {
      const t = snapshot().task;
      return t && t.task_id && t.desktop && idle() ? t.desktop : null;
    },
    30000,
  );
  await sleep(300);
  steps.push(`task-started:${taskDesktop}`);

  // 4. 运行计划：Harness 在任务桌面内完成 6/6 步（Count: 1）。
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
  await sleep(300);
  const run = snapshot().task?.last_run || { executed: 0, total: 0, ok: false };
  steps.push(`task-run:${run.executed}/${run.total}:${run.ok ? "ok" : "failed"}`);
  if (!run.ok || run.executed !== run.total) throw new Error(`E2E: 任务计划未全部通过（${JSON.stringify(run)}）`);

  // 5. 侧栏「任务桌面」应自动出现该任务桌面。
  const attachBtn = await until(
    "侧栏出现任务桌面附着按钮",
    () => {
      const s = snapshot();
      const t = s.task;
      if (!t || !t.desktop || !Array.isArray(s.tasks) || !s.tasks.some((x) => x.desktop === t.desktop)) return null;
      const b = document.querySelector(`.rail [data-action="attach-task"][data-desktop="${t.desktop}"]`);
      return b && !b.disabled && idle() ? b : null;
    },
    20000,
  );
  steps.push("rail-task-listed");

  // 6. 点击「附着」：监视台自己的 vdmcp-mcp 会话 vd_attach → 选桌 → vd_windows → 截屏。
  attachBtn.click();
  steps.push("click:attach-task");
  await until(
    "已附着任务桌面并出现画面",
    () => {
      const s = snapshot();
      return (
        s.selected_desktop === taskDesktop &&
        Array.isArray(s.attached) &&
        s.attached.includes(taskDesktop) &&
        s.windows > 0 &&
        s.shot &&
        s.shot.width > 0 &&
        idle()
      );
    },
    30000,
  );
  await sleep(350);
  const attachedState = snapshot();
  steps.push(
    `attached:${attachedState.selected_desktop}:win=${attachedState.windows}:shot=${attachedState.shot.width}x${attachedState.shot.height}`,
  );

  // 7. 人工接管（全部由监视台自己的会话发起）：dock 扫描 → 点 Increment 行（打开操作抽屉并预填）→ 查找 → 调用 Invoke。
  const scanBtn = await until("dock 扫描按钮可用", () => {
    const b = document.querySelector('.dock [data-action="scan"]');
    return b && !b.disabled && idle() ? b : null;
  }, 10000);
  scanBtn.click();
  steps.push("click:scan");
  await until(
    "扫描出控件",
    () => {
      const s = snapshot();
      return s.controls > 0 && idle();
    },
    20000,
  );
  steps.push(`scan:${snapshot().controls}`);

  const row = await until(
    "Increment 控件行",
    () => {
      const rows = Array.from(document.querySelectorAll(".dock .ctl-row"));
      return rows.find((r) => (r.textContent || "").includes("Increment")) || null;
    },
    10000,
  );
  row.click();
  steps.push("pick:Increment");

  const findBtn = await until("查找按钮可用（抽屉已打开并预填）", () => {
    const b = document.querySelector('.inspector [data-action="find"]');
    return b && !b.disabled && idle() ? b : null;
  }, 10000);
  findBtn.click();
  steps.push("click:find");

  const invokeBtn = await until("调用按钮可用（查找命中了控件）", () => {
    const b = document.querySelector('.inspector [data-action="invoke"]');
    return b && !b.disabled && idle() ? b : null;
  }, 20000);
  invokeBtn.click();
  steps.push("click:invoke");

  const note = await until(
    "调用结果出现",
    () => {
      const el = document.querySelector(".inspector .result-note");
      return el && el.textContent && el.textContent.includes("界面已变化") && idle() ? el.textContent.trim() : null;
    },
    25000,
  );
  await sleep(450);
  const after = snapshot();
  steps.push(`takeover:${note}`);
  if (!(after.shot_seq > attachedState.shot_seq)) {
    throw new Error(`E2E: 接管调用后主舞台画面没有刷新（${attachedState.shot_seq} → ${after.shot_seq}）`);
  }
  steps.push(`shot_seq:${attachedState.shot_seq}->${after.shot_seq}`);
  if (after.selected_desktop !== taskDesktop) throw new Error("E2E: 接管后选中的桌面不再是任务桌面");

  // 8. 关掉操作抽屉，让截图展示干净的主舞台 + 控件列表。
  const closeActions = await until("关闭操作面板按钮", () => document.querySelector('.inspector [data-action="close-actions"]'));
  closeActions.click();
  await until("操作抽屉已关闭", () => !document.querySelector(".inspector") && snapshot().actions_open === false);
  await sleep(300);
  steps.push("drawer-closed");

  return { ok: true, steps, task_desktop: taskDesktop, note, state: snapshot() };
})();