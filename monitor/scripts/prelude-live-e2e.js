// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Renderer-side E2E prelude for Alpha 10 — live refresh (auto polling).
// Executed inside the real Electron renderer by `electron/main.cjs`; it only
// clicks the real DOM — no direct IPC calls — so every step goes through
// React → preload → IPC → vdmcp-mcp → the private Windows desktop.
//
// Flow: make sure the dock 实时 toggle is on → 新建桌面 → 操作 drawer → 启动程序
// → close drawer → wait for poll-driven screenshots (shot_seq advances with
// no click) → toggle 实时 off → shot_seq stays frozen → toggle 实时 on →
// shot_seq advances again → dock 扫描 → pick Increment → 查找 → 调用 Invoke →
// `界面已变化` → one more poll-driven frame arrives after the action.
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
  const liveBtn = () => document.querySelector('.dock [data-action="toggle-live"]');

  const setInputValue = (el, value) => {
    const proto = el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
    setter.call(el, value);
    el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
  };

  if (!opts.target) throw new Error("prelude: opts.target 为空");

  // 0. Theme
  const wantTheme = opts.mode === "dark" ? "dark" : "light";
  if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
    document.querySelector('[data-action="theme"]').click();
    await sleep(300);
    steps.push(`theme:${wantTheme}`);
  }

  // 1. Live toggle present and on
  const btn0 = await until("dock「实时」切换按钮", () => liveBtn());
  if (btn0.getAttribute("aria-pressed") !== "true") {
    btn0.click();
    await until("实时切换为开", () => liveBtn().getAttribute("aria-pressed") === "true" && snapshot().live === true);
  }
  steps.push("live:on");

  // 2. New private desktop
  document.querySelector('.rail [data-action="new-desktop"]').click();
  steps.push("click:new-desktop");
  await until("桌面创建并选中", () => document.querySelector(".desktop-item.is-active") && snapshot().selected_desktop && idle());
  await sleep(300);

  // 3. 操作 drawer → 启动程序 → probe window on the private desktop
  const openActionsBtn = await until("舞台「操作」按钮", () => {
    const b = document.querySelector('.stage [data-action="open-actions"]');
    return b && !b.disabled && idle() ? b : null;
  });
  openActionsBtn.click();
  steps.push("click:open-actions");
  const pathInput = await until("launch 输入框", () => {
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
  await sleep(300);
  const closeActions = await until("关闭操作面板按钮", () => document.querySelector('.inspector [data-action="close-actions"]'));
  closeActions.click();
  await until("操作抽屉已关闭", () => !document.querySelector(".inspector") && snapshot().actions_open === false);
  steps.push("drawer-closed");

  // 4. Poll-driven refresh: shot_seq must advance with no click at all.
  const s0 = snapshot().shot_seq || 0;
  await until("live: 自动刷帧（无需点击）", () => (snapshot().shot_seq || 0) >= s0 + 2 && idle(), 15000);
  steps.push("live:auto-refresh");

  // 5. Turn live off: shot_seq must stay frozen for two intervals.
  await until("dock「实时」按钮可用", () => liveBtn() && idle());
  liveBtn().click();
  await until("实时切换为关", () => liveBtn().getAttribute("aria-pressed") === "false" && snapshot().live === false);
  await sleep(400);
  const sFrozen = snapshot().shot_seq || 0;
  await sleep(2800);
  const sAfterPause = snapshot().shot_seq || 0;
  if (sAfterPause !== sFrozen) throw new Error(`实时关闭后仍在截屏：${sFrozen} → ${sAfterPause}`);
  steps.push("live:paused");

  // 6. Turn live back on: shot_seq must advance again.
  liveBtn().click();
  await until("实时切换为开（恢复）", () => liveBtn().getAttribute("aria-pressed") === "true" && snapshot().live === true);
  const sResumed = snapshot().shot_seq || 0;
  await until("live: 恢复后再次自动刷帧", () => (snapshot().shot_seq || 0) > sResumed && idle(), 12000);
  steps.push("live:resumed");

  // 7. Manual flow still works: scan → pick Increment → find → invoke
  const scanBtn = await until("扫描按钮可用", () => {
    const b = document.querySelector('.dock [data-action="scan"]');
    return b && !b.disabled && idle() ? b : null;
  });
  scanBtn.click();
  steps.push("click:scan");
  await until("控件列表出现", () => (snapshot().controls || 0) > 0 && idle());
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
  const invokeBtn = await until("调用按钮可用", () => {
    const b = document.querySelector('.inspector [data-action="invoke"]');
    return b && !b.disabled && idle() ? b : null;
  });
  const seqBefore = snapshot().shot_seq || 0;
  invokeBtn.click();
  steps.push("click:invoke");
  await until("调用结果出现", () => document.querySelector(".inspector .result-note"));
  await until("调用后的重扫与重截完成", () => (snapshot().shot_seq || 0) > seqBefore && idle(), 25000);
  await sleep(300);
  steps.push("invoked");

  // 8. Live loop keeps going after the manual action: one more frame arrives.
  const sAfterInvoke = snapshot().shot_seq || 0;
  await until("live: 调用后继续自动刷帧", () => (snapshot().shot_seq || 0) > sAfterInvoke && idle(), 10000);
  await sleep(1300);
  steps.push("live:after-invoke");

  const note = document.querySelector(".inspector .result-note")?.textContent ?? "";
  return { ok: true, steps, note, state: snapshot() };
})();