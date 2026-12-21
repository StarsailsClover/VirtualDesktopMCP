// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Renderer-side E2E prelude for Alpha 8 — the command palette and the
// on-demand actions drawer. Executed inside the real Electron renderer by
// `electron/main.cjs`; it only dispatches real keyboard events / DOM clicks.
//
// Flow: Ctrl K → type 新建 → Enter creates a private desktop → Ctrl K → type
// 启动程序 → Enter opens the drawer with the path field focused → launch the
// probe → Esc closes the drawer → dock 扫描 → click Increment (drawer opens
// pre-filled) → 查找 → Invoke (interface changed) → Esc → Ctrl K again and
// leave the palette open for the screenshot.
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

  const press = (target, key, extra = {}) => {
    target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...extra }));
  };

  const openPalette = async () => {
    press(window, "k", { ctrlKey: true });
    return until(
      "命令面板打开并聚焦搜索框",
      () => {
        const input = document.querySelector(".palette input");
        return input && document.activeElement === input && snapshot().palette_open ? input : null;
      },
      8000,
    );
  };

  const labels = () => Array.from(document.querySelectorAll(".palette-item .palette-label")).map((e) => e.textContent || "");

  if (!opts.target) throw new Error("prelude: opts.target 为空");

  // 0. 固定主题
  const wantTheme = opts.mode === "dark" ? "dark" : "light";
  if ((document.documentElement.dataset.theme || "light") !== wantTheme) {
    document.querySelector('[data-action="theme"]').click();
    await sleep(300);
    steps.push(`theme:${wantTheme}`);
  }

  // 1. Ctrl K → 输入「新建」→ Enter：不经任何按钮，直接由命令面板新建私有桌面。
  let input = await openPalette();
  steps.push("ctrl-k:palette-open");
  setValue(input, "新建");
  await until("过滤出「新建私有桌面」", () => labels().length >= 1 && labels()[0].includes("新建私有桌面"));
  steps.push(`palette-filter:${labels().join("|")}`);
  press(input, "Enter");
  const created = await until(
    "命令面板关闭且新桌面已选中",
    () => {
      const s = snapshot();
      return !document.querySelector(".palette") && s.palette_open === false && s.selected_desktop && document.querySelector(".desktop-item.is-active") && idle()
        ? s.selected_desktop
        : null;
    },
    30000,
  );
  steps.push(`palette:new-desktop:${created}`);
  await sleep(300);

  // 2. Ctrl K → 输入「启动程序」→ Enter：抽屉打开并自动聚焦路径输入框。
  input = await openPalette();
  setValue(input, "启动程序");
  await until("过滤出「启动程序…」", () => labels().some((l) => l.includes("启动程序")));
  press(input, "Enter");
  const pathEl = await until(
    "操作抽屉打开且路径输入框获得焦点",
    () => {
      const el = document.getElementById("vdmcp-launch-path");
      return el && document.querySelector(".inspector") && document.activeElement === el ? el : null;
    },
    8000,
  );
  steps.push("palette:launch-drawer-focused");

  setValue(pathEl, opts.target);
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
  await sleep(350);
  steps.push("window-captured");

  // 3. Esc 关闭操作抽屉（全局键盘层）
  press(window, "Escape");
  await until("Esc 关闭操作抽屉", () => !document.querySelector(".inspector") && snapshot().actions_open === false);
  steps.push("esc:drawer-closed");

  // 4. dock 扫描 → 点 Increment 行自动打开抽屉并预填 → 查找 → 调用 Invoke
  const scanBtn = await until("扫描按钮可用", () => {
    const b = document.querySelector('.dock [data-action="scan"]');
    return b && !b.disabled && idle() ? b : null;
  });
  scanBtn.click();
  await until("控件列表出现", () => (snapshot().controls || 0) > 0 && idle());
  steps.push("controls-scanned");

  const row = await until("Increment 控件行", () =>
    Array.from(document.querySelectorAll(".dock .ctl-row")).find((el) => el.textContent.includes("Increment")),
  );
  row.click();
  const findBtn = await until("控件行打开抽屉且查找可用", () => {
    const b = document.querySelector('.inspector [data-action="find"]');
    return b && !b.disabled && idle() ? b : null;
  });
  steps.push("row:drawer-opened");
  findBtn.click();
  const invokeBtn = await until("调用按钮可用", () => {
    const b = document.querySelector('.inspector [data-action="invoke"]');
    return b && !b.disabled && idle() ? b : null;
  }, 20000);
  invokeBtn.click();
  const note = await until(
    "调用结果出现（界面已变化）",
    () => {
      const el = document.querySelector(".inspector .result-note");
      return el && el.textContent && el.textContent.includes("界面已变化") && idle() ? el.textContent.trim() : null;
    },
    25000,
  );
  await sleep(350);
  steps.push(`invoke:${note}`);

  // 5. Esc 关闭抽屉 → Ctrl K 再次打开命令面板（空查询，列出全部命令）留作截图。
  press(window, "Escape");
  await until("Esc 关闭抽屉", () => !document.querySelector(".inspector") && snapshot().actions_open === false);
  const input2 = await openPalette();
  const count = await until("命令面板列出全部命令", () => {
    const n = document.querySelectorAll(".palette-item").length;
    return n >= 6 ? n : null;
  });
  steps.push(`palette:reopened:${count}`);
  if (input2.value !== "") throw new Error("E2E: 命令面板重新打开后查询应为空");
  await sleep(300);
  return { ok: true, steps, note, state: snapshot() };
})();