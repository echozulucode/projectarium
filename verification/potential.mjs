// PA-I68: Most space ranking from saved estimates (ui/potential.ts).
import assert from "node:assert/strict";
import { test } from "node:test";
import { compareSpace, estimate, total } from "../ui/potential.ts";

const saved = (id, fields = {}) => ({ id, blocked: false, pending: false, ...fields });

test("Deep clean is the larger scope and is never added to Clean", () => {
  const e = estimate(saved("a", { clean: 400, deep: 900, deep_checked: 5 }), undefined);
  assert.deepEqual([e.section, e.scope, e.bytes, e.checked], ["ranked", "Deep clean", 900, 5]);
  assert.equal(total([e]), 900);
});

test("Clean uses this session's measurement before the saved one", () => {
  assert.equal(estimate(saved("a", { clean: 400, clean_checked: 3 }), 700).bytes, 700);
  const e = estimate(saved("a", { clean: 400, clean_checked: 3 }), undefined);
  assert.deepEqual([e.scope, e.bytes, e.checked], ["Clean", 400, 3]);
});

test("Blocked, empty, unknown and changed are explicit", () => {
  assert.equal(estimate(saved("a", { clean: 400, blocked: true }), 400).section, "blocked");
  assert.equal(estimate(saved("a", { clean: 0 }), undefined).section, "empty");
  assert.equal(estimate(undefined, undefined).section, "unknown");
  assert.equal(estimate(saved("a", { clean: 5, pending: true }), undefined).pending, true);
  assert.equal(estimate(saved("a", { clean: 5 }), undefined, true).pending, true);
  assert.equal(estimate(saved("a", { clean: -1, deep: null }), undefined).section, "unknown");
});

test("Largest first, older first on ties, then blocked, empty and unknown", () => {
  const row = (path, e, age) => ({ path, estimate: e, age });
  const rows = [
    row("unknown", estimate(undefined, undefined), 1),
    row("empty", estimate(saved("e", { clean: 0 }), undefined), 1),
    row("blocked", estimate(saved("b", { blocked: true }), undefined), 1),
    row("tie-new", estimate(saved("t", { clean: 50 }), undefined), 20),
    row("tie-old", estimate(saved("t", { clean: 50 }), undefined), 10),
    row("big", estimate(saved("g", { clean: 10, deep: 500 }), undefined), 30),
    row("tie-undated", estimate(saved("t", { clean: 50 }), undefined), null),
  ];
  rows.sort(compareSpace);
  assert.deepEqual(rows.map((r) => r.path), [
    "big",
    "tie-old",
    "tie-new",
    "tie-undated",
    "blocked",
    "empty",
    "unknown",
  ]);
  assert.equal(total(rows.map((r) => r.estimate)), 650);
});
