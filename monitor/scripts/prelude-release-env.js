// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Release smoke prelude: reports the packaged runtime env so the install smoke
// can assert the installed copy reports the expected version and resolves both
// bundled Rust binaries from its own resources directory.

(async () => {
  const env = await window.vdmcp.env();
  return { ok: env.packaged === true, ...env };
})()
