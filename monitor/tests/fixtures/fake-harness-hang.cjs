// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
// Alpha 20 test fixture: prints a stderr line but never the HTTP ready line.
"use strict";
process.stderr.write("fake-harness starting (no HTTP ready line)\n");
setInterval(() => {}, 1000);
