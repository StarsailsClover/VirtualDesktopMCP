// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 21: unit tests for the main-process URL / IPC sender policy.

import test from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { isTrustedFrameUrl, isTrustedSender } = require("../electron/policy.cjs");

test("production trust accepts only the exact built index.html file URL", () => {
  const appUrl = "file:///D:/repo/monitor/dist/index.html";
  const opts = { appUrl };
  assert.equal(isTrustedFrameUrl(appUrl, opts), true);
  assert.equal(isTrustedFrameUrl(appUrl + "#tasks", opts), true);
  assert.equal(isTrustedFrameUrl(appUrl + "?tab=task", opts), true);
  assert.equal(isTrustedFrameUrl("file:///D:/repo/monitor/dist/index.html.evil", opts), false);
  assert.equal(isTrustedFrameUrl("file:///D:/repo/monitor/other/dist/index.html", opts), false);
  assert.equal(isTrustedFrameUrl("file:///D:/repo/monitor/dist/index.html/extra", opts), false);
  assert.equal(isTrustedFrameUrl("file://host/evil/dist/index.html", opts), false);
  assert.equal(isTrustedFrameUrl("http://localhost:5199/", opts), false);
  assert.equal(isTrustedFrameUrl("https://evil.example/index.html", opts), false);
  assert.equal(isTrustedFrameUrl("", opts), false);
  assert.equal(isTrustedFrameUrl("not a url", opts), false);
  assert.equal(isTrustedFrameUrl(appUrl, {}), false);
});

test("development trust requires the exact dev origin (no prefix bypass)", () => {
  const devUrl = "http://127.0.0.1:5199/";
  const opts = { devUrl };
  assert.equal(isTrustedFrameUrl("http://127.0.0.1:5199/", opts), true);
  assert.equal(isTrustedFrameUrl("http://127.0.0.1:5199/some/route", opts), true);
  assert.equal(isTrustedFrameUrl("http://127.0.0.1:5199.evil.example/", opts), false);
  assert.equal(isTrustedFrameUrl("http://localhost.evil.example:5199/", opts), false);
  assert.equal(isTrustedFrameUrl("http://127.0.0.1:51991/", opts), false);
  assert.equal(isTrustedFrameUrl("https://127.0.0.1:5199/", opts), false);
  assert.equal(isTrustedFrameUrl("http://127.0.0.1:5199@evil.example/", opts), false);
  assert.equal(isTrustedFrameUrl("file:///D:/repo/monitor/dist/index.html", opts), false);
});

test("IPC sender must be the top-level frame with a trusted URL", () => {
  const appUrl = "file:///D:/repo/monitor/dist/index.html";
  const opts = { appUrl };
  const mainFrame = { url: appUrl };
  const sender = { mainFrame };
  assert.equal(isTrustedSender({ sender, senderFrame: mainFrame }, opts), true);

  // Subframe pointing at a trusted-looking URL is still rejected.
  const iframe = { url: appUrl };
  assert.equal(isTrustedSender({ sender, senderFrame: iframe }, opts), false);
  // Missing sender / frame / mainFrame.
  assert.equal(isTrustedSender(null, opts), false);
  assert.equal(isTrustedSender({}, opts), false);
  assert.equal(isTrustedSender({ sender: {}, senderFrame: { url: appUrl } }, opts), false);
  assert.equal(isTrustedSender({ sender: { mainFrame }, senderFrame: null }, opts), false);
  // Main frame with an untrusted URL.
  const evilMain = { url: "file:///D:/repo/monitor/dist/index.html.evil" };
  assert.equal(isTrustedSender({ sender: { mainFrame: evilMain }, senderFrame: evilMain }, opts), false);
});
