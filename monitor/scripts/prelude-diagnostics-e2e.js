// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 29: renderer-side E2E prelude for the diagnostics bundle. Executed
// inside the real packaged Electron renderer by `electron/main.cjs`. It only
// clicks the real DOM — no direct IPC calls:
//
//   sidebar 新建桌面 → wait selected → dock 活动 tab → sidebar footer
//   「导出诊断包」button → wait until `window.__VDMCP_SMOKE__().diagnostics`
//   reports the exported zip path → confirm the activity log line is visible.
//
// Returns `{ ok, steps, path, logSeen, state }`; `scripts/verify-packaged-e2e.mjs`
// (kind `diag`) then validates the zip on disk.

(async () => {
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

  // 1. 新建桌面：让诊断包的 UI 快照带有真实状态
  const newBtn = await until("新建桌面按钮可用", () => {
    const b = document.querySelector('.rail [data-action="new-desktop"]');
    return b && !b.disabled && idle() ? b : null;
  });
  newBtn.click();
  steps.push("click:new-desktop");
  await until(
    "桌面创建并选中",
    () => document.querySelector(".desktop-item.is-active") && snapshot().selected_desktop && idle(),
    30000,
  );
  await sleep(300);

  // 2. 切到「活动」标签，导出结果的日志行直接可见
  const actTab = await until("活动标签", () => document.querySelector('.dock [data-action="tab-activity"]'));
  actTab.click();
  steps.push("tab:activity");
  await sleep(250);

  // 3. 点侧栏页脚的「导出诊断包」按钮
  const exportBtn = await until("导出诊断包按钮可用", () => {
    const b = document.querySelector('.rail [data-action="export-diagnostics"]');
    return b && !b.disabled && idle() ? b : null;
  });
  exportBtn.click();
  steps.push("click:export-diagnostics");

  // 4. 等导出路径出现在快照中（App 在 IPC 返回后设置 diagPath 并 pushLog）
  const path = await until(
    "诊断包导出路径",
    () => {
      const p = snapshot().diagnostics;
      return typeof p === "string" && p.length > 0 ? p : null;
    },
    30000,
  );
  await sleep(350);
  steps.push("diagnostics-exported");

  const dockText = document.querySelector(".dock")?.textContent ?? "";
  const logSeen = dockText.includes("诊断包已导出") && dockText.includes(path);
  const state = snapshot();

  return { ok: true, steps, path, logSeen, state };
})();
