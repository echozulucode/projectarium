import { test } from "node:test";
import assert from "node:assert/strict";
import {
  completedProjects,
  reconcile,
  remainingQueue,
} from "../ui/continuity.ts";

const project = (id, path = id, stale = false) => ({
  candidate: { id, path },
  stale,
});
test("keep only the same visible checkout at the reviewed path", () => {
  const selected = { one: "a", two: "b", three: "c", four: "d", five: "e" };
  const scope = [
    project("one", "a"),
    project("two", "moved"),
    project("three", "c", true),
    project("replacement", "d"),
    project("new"),
  ];
  assert.deepEqual(reconcile(selected, scope).removed, [
    "two",
    "three",
    "four",
    "five",
  ]);
  assert.deepEqual(reconcile({}, scope).removed, []);
});
test("a partial receipt never completes failed, skipped or declined projects", () => {
  const entries = ["a", "a", "b", "b", "c", "d", "e"].map(
    (checkout_id, id) => ({ checkout_id, id: String(id) }),
  );
  const items = [
    "quarantined",
    "quarantined",
    "quarantined",
    "blocked",
    "skipped",
  ].map((status, i) => ({ entry: entries[i], status }));
  assert.deepEqual([...completedProjects(entries, items)], ["a"]);
  assert.equal(completedProjects(entries, []).size, 0);
  assert.equal(
    completedProjects(entries, [
      { entry: { id: "6", checkout_id: "wrong" }, status: "quarantined" },
    ]).size,
    0,
  );
});
test("the continuation keeps original order and does not revisit declined work", () => {
  const queue = Array.from({ length: 70 }, (_, i) => String(i));
  const visible = ["new", ...queue.filter((k) => k !== "65").reverse()];
  const first = remainingQueue(queue, visible, queue.slice(0, 32));
  assert.equal(first.length, 37);
  const second = remainingQueue(first, visible, first.slice(0, 32));
  assert.deepEqual(second, ["64", "66", "67", "68", "69"]);
  assert.deepEqual(remainingQueue(second, visible, second), []);
});
