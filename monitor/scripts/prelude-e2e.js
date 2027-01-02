// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Renderer-side E2E prelude for the live smoke (executed inside the real
// Electron renderer by `electron/main.cjs` when VDMCP_MONITOR_SMOKE_PRELUDE is
// set). It only clicks the real DOM — no direct IPC calls — so every step goes
// through React → preload → IPC → vdmcp-mcp → the private Windows desktop.
//
// Alpha 8 flow: sidebar 新建桌面 → toolbar 操作 opens the actions drawer →
// 启动程序 → close drawer → dock 扫描 → click the Increment row (opens the
// drawer pre-filled) → 查找 → 调用 Invoke → Count: 1 / 界面已变化.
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

  // 1. 侧栏「＋」新建私有桌面
  document.querySelector('.rail [data-action="new-desktop"]').click();
  steps.push("click:new-desktop");
  await until(
    "桌面创建并选中",
    () => document.querySelector(".desktop-item.is-active") && snapshot().selected_desktop && idle(),
  );
  await sleep(350);

  // 2. 舞台工具条「操作」打开抽屉 → 在「启动程序」里启动目标程序
  const openActionsBtn = await until("舞台「操作」按钮", () => {
    const b = document.querySelector('.stage [data-action="open-actions"]');
    return b && !b.disabled && idle() ? b : null;
  });
  openActionsBtn.click();
  steps.push("click:open-actions");
  const pathInput = await until("launch 输入框（操作抽屉已打开）", () => {
    const el = document.getElementById("vdmcp-launch-path");
    return el && document.querySelector(".inspector") ? el : null;
  });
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
  await sleep(400);
  steps.push("window-captured");

  // 关闭操作抽屉（Esc），回到主舞台
  const closeActions = await until("关闭操作面板按钮", () => document.querySelector('.inspector [data-action="close-actions"]'));
  closeActions.click();
  await until("操作抽屉已关闭", () => !document.querySelector(".inspector") && snapshot().actions_open === false);
  steps.push("drawer-closed");

  // 3. 底部 dock 右侧图标按钮：扫描 UIA 控件
  const scanBtn = await until("扫描按钮可用", () => {
    const b = document.querySelector('.dock [data-action="scan"]');
    return b && !b.disabled && idle() ? b : null;
  });
  scanBtn.click();
  steps.push("click:scan");
  await until("控件列表出现", () => (snapshot().controls || 0) > 0 && idle());
  await sleep(300);
  steps.push("controls-scanned");

  // 4. 点 Increment 控件行：自动打开操作抽屉并填入名称 → 查找 → 调用 Invoke
  const row = await until("Increment 控件行", () =>
    Array.from(document.querySelectorAll(".dock .ctl-row")).find((el) => el.textContent.includes("Increment")),
  );
  row.click();
  steps.push("click:control-row");
  const findBtn = await until("查找按钮可用（抽屉已打开并预填）", () => {
    const b = document.querySelector('.inspector [data-action="find"]');
    return b && !b.disabled && idle() ? b : null;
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
  // Alpha 28: platform-sensitive copy actually rendered by the packaged app
  // (checked by scripts/verify-packaged-e2e.mjs --macos-copy).
  const clean = (v) => String(v ?? "").replace(/\s+/g, " ").trim();
  const copy = {
    launchPlaceholder: clean(pathInput.getAttribute("placeholder")),
    launchButton: clean(launchBtn.textContent),
    engine: clean(document.querySelector(".insp-foot span")?.textContent),
    scanTitle: clean(scanBtn.getAttribute("title")),
    sideNote: clean(document.querySelector(".side-note")?.textContent),
    sideNoteTitle: clean(document.querySelector(".side-note")?.getAttribute("title")),
  };
  const state = snapshot();

  // 5. 深色截图：切到「活动」标签展示操作日志（抽屉保持打开）
  if (opts.mode === "dark") {
    document.querySelector('.dock [data-action="tab-activity"]').click();
    await sleep(350);
    steps.push("tab:activity");
  }

  return { ok: true, steps, note, copy, state };
})();