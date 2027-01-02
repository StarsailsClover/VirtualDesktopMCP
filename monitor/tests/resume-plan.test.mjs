// SPDX-License-Identifier: LicenseRef-AGPLNC-3.0
// Copyright (c) 2026 StarsailsClover
//
// Alpha 31: unit tests for the pure history-resume helpers
// (describeStep / resumeSlice / liveTaskForEntry).

import { test } from "node:test";
import assert from "node:assert/strict";

import { describeStep, liveTaskForEntry, resumeSlice } from "../src/planSummary.ts";

const PLAN = [
  { op: "launch", path: "/usr/bin/say" },
  { op: "windows" },
  { op: "scan" },
  { op: "find", query: "Increment" },
  { op: "act", query: "Increment", action: "invoke" },
  { op: "expect", kind: "text", text: "Count: 1" },
  { op: "sleep", ms: 50 },
];

test("describeStep: known ops list their key arguments in a fixed order", () => {
  assert.equal(describeStep(PLAN[0]), "launch /usr/bin/say");
  assert.equal(describeStep(PLAN[1]), "windows");
  assert.equal(describeStep(PLAN[3]), "find Increment");
  assert.equal(describeStep(PLAN[4]), "act Increment invoke");
  assert.equal(describeStep(PLAN[5]), "expect text Count: 1");
  assert.equal(describeStep(PLAN[6]), "sleep 50");
  // Missing optional args are skipped, not printed as "undefined".
  assert.equal(describeStep({ op: "act", query: "OK" }), "act OK");
  assert.equal(describeStep({ op: "launch" }), "launch");
  // Whitespace-only strings count as absent.
  assert.equal(describeStep({ op: "find", query: "   " }), "find");
});

test("describeStep: unknown ops fall back to scalar arguments, malformed input yields empty", () => {
  assert.equal(describeStep({ op: "custom", a: "x", n: 2, flag: true, skip: { deep: 1 } }), "custom a=x n=2 flag=true");
  assert.equal(describeStep({ op: "custom" }), "custom");
  assert.equal(describeStep({ op: "launch", path: ["/bin/a", "/bin/b"] }), "launch /bin/a");
  assert.equal(describeStep(null), "");
  assert.equal(describeStep("launch"), "");
  assert.equal(describeStep(["launch"]), "");
  assert.equal(describeStep({ op: "  " }), "");
  assert.equal(describeStep({ path: "/bin/a" }), "");
});

test("resumeSlice: slices the suffix, reports 1-based from and the full total", () => {
  const s = resumeSlice(PLAN, 5);
  assert.ok(s);
  assert.equal(s.from, 6);
  assert.equal(s.total, 7);
  assert.deepEqual(s.steps, PLAN.slice(5));
  assert.equal(s.steps.length, 2);
  // Slicing from the first step keeps the whole plan; the result is a copy.
  const all = resumeSlice(PLAN, 0);
  assert.ok(all);
  assert.deepEqual(all.steps, PLAN);
  assert.notEqual(all.steps, PLAN);
  assert.equal(resumeSlice(PLAN, 6).steps.length, 1);
});

test("resumeSlice: rejects non-plans, bad indexes and invalid steps", () => {
  assert.equal(resumeSlice(null, 0), null);
  assert.equal(resumeSlice([], 0), null);
  assert.equal(resumeSlice("plan", 0), null);
  assert.equal(resumeSlice(PLAN, -1), null);
  assert.equal(resumeSlice(PLAN, 7), null);
  assert.equal(resumeSlice(PLAN, 99), null);
  assert.equal(resumeSlice(PLAN, 1.5), null);
  assert.equal(resumeSlice(PLAN, "5"), null);
  assert.equal(resumeSlice(PLAN, NaN), null);
  // A plan containing a bad step is rejected as a whole, even if the bad step
  // is before the slice point.
  assert.equal(resumeSlice([{ op: "" }, { op: "windows" }], 1), null);
  assert.equal(resumeSlice([{ op: "windows" }, null], 0), null);
  assert.equal(resumeSlice([{ op: "windows" }, { nope: 1 }], 0), null);
  assert.equal(resumeSlice([{ op: "windows" }, ["windows"]], 0), null);
});

test("liveTaskForEntry: only the original open, idle task with the same desktop qualifies", () => {
  const tasks = [
    { task_id: "task-1", desktop: "vdmcp-100-0", state: "open", running: false },
    { task_id: "task-2", desktop: "vdmcp-100-1", state: "open", running: true },
    { task_id: "task-3", desktop: "vdmcp-100-2", state: "closed", running: false },
    { task_id: "task-4", desktop: "vdmcp-100-3", state: undefined, running: false },
  ];
  assert.equal(liveTaskForEntry("task-1", "vdmcp-100-0", tasks)?.task_id, "task-1");
  // task_id reused across harness sessions: desktop must match too.
  assert.equal(liveTaskForEntry("task-1", "vdmcp-999-0", tasks), null);
  assert.equal(liveTaskForEntry("task-9", "vdmcp-100-0", tasks), null);
  assert.equal(liveTaskForEntry("", "vdmcp-100-0", tasks), null);
  assert.equal(liveTaskForEntry("task-1", "", tasks), null);
  // Running / closed / unknown-state tasks cannot be resumed on.
  assert.equal(liveTaskForEntry("task-2", "vdmcp-100-1", tasks), null);
  assert.equal(liveTaskForEntry("task-3", "vdmcp-100-2", tasks), null);
  assert.equal(liveTaskForEntry("task-4", "vdmcp-100-3", tasks), null);
  assert.equal(liveTaskForEntry("task-1", "vdmcp-100-0", []), null);
});
