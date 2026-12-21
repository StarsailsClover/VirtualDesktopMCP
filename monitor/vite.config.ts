// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

// The production CSP lives in index.html and allows only same-origin scripts.
// Vite's dev server injects an inline react-refresh preamble, so the policy is
// dropped while serving for development (`npm run dev` + VDMCP_MONITOR_DEV_URL).
function devStripCsp(): Plugin {
  return {
    name: "vdmcp-dev-strip-csp",
    apply: "serve",
    transformIndexHtml(html) {
      return html.replace(/[ \t]*<meta[^>]*http-equiv="Content-Security-Policy"[^>]*>\s*/i, "");
    },
  };
}

// Renderer build for the Electron monitor. In production Electron loads
// dist/index.html from disk (file://), so assets are emitted with relative
// URLs ("base: './'") and the strict CSP in index.html applies.
export default defineConfig({
  root: ".",
  base: "./",
  plugins: [react(), devStripCsp()],
  build: {
    outDir: "dist",
    emptyOutDir: true,
    target: "chrome140",
    sourcemap: false,
  },
  server: { port: 5199, strictPort: true, host: "127.0.0.1" },
});