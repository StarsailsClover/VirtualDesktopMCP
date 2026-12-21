// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Renderer-side E2E prelude for the live smoke (executed inside the real
// Electron renderer by `electron/main.cjs` when VDMCP_MONITOR_SMOKE_PRELUDE is
// set). It only clicks the real DOM — no direct IPC calls — so every step goes
// through React → preload → IPC → vdmcp-mcp → the private Windows desktop.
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

  const setInputValue = (el, value) => {
    const proto = el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
    setter.call(el, value);
    el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
  };

  if (!opts.target) throw new Error("prelude: opts.target 为空");

  // 0. 固定主题：mode=light 或 dark（系统偏好随机器而异，这里显式切换一次）
  const wantTheme = opts.mode === "dark" ? "dark" : "light";
  if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
    document.querySelector('[data-action="theme"]').click();
    await sleep(300);
    steps.push(`theme:${wantTheme}`);
  }

  // 1. 新建私有桌面
  document.querySelector('.rail [data-action="new-desktop"]').click();
  steps.push("click:new-desktop");
  await until(
    "桌面创建并选中",
    () => document.querySelector(".desktop-item.is-active") && document.querySelector('.inspector .micro')?.textContent?.includes("目标 ·"),
  );
  await sleep(400);

  // 2. 在私有桌面里启动目标程序（右侧操作面板 → 启动程序）
  const pathInput = await until("launch 输入框", () => document.getElementById("vdmcp-launch-path"));
  setInputValue(pathInput, opts.target);
  const launchBtn = await until("launch 按钮可用", () => {
    const b = document.querySelector('.inspector [data-action="launch"]');
    return b && !b.disabled ? b : null;
  });
  launchBtn.click();
  steps.push("click:launch");

  await until("窗口出现且已截屏", () => {
    const s = snapshot();
    return s.windows > 0 && s.shot && s.shot.width > 0 && idle();
  }, 30000);
  await sleep(500);
  steps.push("window-captured");

  // 3. 扫描 UIA 控件
  const scanBtn = await until("扫描按钮可用", () => {
    const b = document.querySelector('.dock [data-action="scan"]');
    return b && !b.disabled ? b : null;
  });
  scanBtn.click();
  steps.push("click:scan");
  await until("控件列表出现", () => (snapshot().controls || 0) > 0 && idle());
  await sleep(300);
  steps.push("controls-scanned");

  // 4. 选中 Increment 控件 → 查找 → 调用 Invoke
  const row = await until("Increment 控件行", () =>
    Array.from(document.querySelectorAll(".ctl-row")).find((el) => el.textContent.includes("Increment")),
  );
  row.click();
  steps.push("click:control-row");
  const findBtn = await until("查找按钮可用", () => {
    const b = document.querySelector('.inspector [data-action="find"]');
    return b && !b.disabled ? b : null;
  });
  findBtn.click();
  steps.push("click:find");
  await until("查找结果卡片", () => document.querySelector(".inspector .result-card .result-name") && idle());
  await sleep(200);
  steps.push("found");

  const invokeBtn = await until("调用按钮可用", () => {
    const b = document.querySelector('.inspector [data-action="invoke"]');
    return b && !b.disabled ? b : null;
  });
  const seqBefore = snapshot().shot_seq || 0;
  invokeBtn.click();
  steps.push("click:invoke");
  await until("调用结果出现", () => document.querySelector(".inspector .result-note"));
  // handleAct 随后还会静默重扫 + 重新截屏：等截屏序号前进且界面回到空闲。
  await until("调用后的重扫与重截完成", () => (snapshot().shot_seq || 0) > seqBefore && idle(), 25000);
  await sleep(400);
  steps.push("invoked");

  const note = document.querySelector(".inspector .result-note")?.textContent ?? "";
  const state = snapshot();

  // 5. 深色截图：主题已在第 0 步固定为 dark；这里再切到「活动」标签展示操作日志
  if (opts.mode === "dark") {
    document.querySelector('.dock [data-action="tab-activity"]').click();
    await sleep(350);
    steps.push("tab:activity");
  }

  return { ok: true, steps, note, state };
})();