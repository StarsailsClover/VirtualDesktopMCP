// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 21: pure URL / sender policy used by the Electron main process (and
// unit-tested without Electron). Kept separate from main.cjs so the trust
// boundary can be verified with plain Node.

"use strict";

function isTrustedFrameUrl(frameUrl, opts = {}) {
  if (typeof frameUrl !== "string" || !frameUrl) return false;
  const devUrl = typeof opts.devUrl === "string" ? opts.devUrl : "";
  let frame;
  try {
    frame = new URL(frameUrl);
  } catch {
    return false;
  }

  if (devUrl) {
    let dev;
    try {
      dev = new URL(devUrl);
    } catch {
      return false;
    }
    if (dev.protocol !== "http:" && dev.protocol !== "https:") return false;
    if (frame.protocol !== "http:" && frame.protocol !== "https:") return false;
    // Dev mode: only the exact Vite dev origin (scheme + host + port); paths
    // differ during HMR / client-side navigation.
    return frame.origin === dev.origin;
  }

  const appUrl = typeof opts.appUrl === "string" ? opts.appUrl : "";
  if (!appUrl) return false;
  let app;
  try {
    app = new URL(appUrl);
  } catch {
    return false;
  }
  if (frame.protocol !== "file:" || app.protocol !== "file:") return false;
  // Production: exact built index.html on the same file host; query/hash are
  // ignored, extra path segments or sibling files are not accepted.
  return frame.host === app.host && frame.pathname === app.pathname;
}

/**
 * Accept IPC only from the trusted top-level renderer frame. Subframes
 * (iframes / embedded content) are rejected even if they inherit a matching
 * URL, and the frame URL must pass `isTrustedFrameUrl`.
 */
function isTrustedSender(event, opts = {}) {
  if (!event || !event.sender || !event.senderFrame) return false;
  const mainFrame = event.sender.mainFrame;
  if (!mainFrame || event.senderFrame !== mainFrame) return false;
  return isTrustedFrameUrl(event.senderFrame.url || "", opts);
}

module.exports = { isTrustedFrameUrl, isTrustedSender };
