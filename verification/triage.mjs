import assert from "node:assert/strict";
import { test } from "node:test";
import { duplicateGroups, isOlder, lastSignal } from "../ui/triage.ts";

const groupA = "a".repeat(64);
const groupB = "b".repeat(64);
const groupC = "c".repeat(64);

function fixture() {
  const projects = [];
  const observed = {};
  function add(id, origin, activity = {}, git = {}, path = id) {
    const project = { candidate: { id, path }, stale: false };
    projects.push(project);
    observed[id] = {
      id,
      git: { remote: "origin", origin, ...git },
      activity: { id, rating: "dormant", since: 100, ...activity },
    };
    return project;
  }
  return { projects, observed, add };
}

const ids = (groups) => groups.map((g) => g.items.map((p) => p.candidate.id));

test("older requires a dated dormant signal strictly before the window", () => {
  const base = { rating: "dormant", since: 100, last_commit: 80 };
  assert.equal(lastSignal(undefined), null);
  assert.equal(lastSignal({ last_write: null, last_commit: null }), null);
  assert.equal(lastSignal({ ...base, last_write: 85 }), 85);
  assert.equal(lastSignal({ ...base, last_write: 25 }), 80);
  assert(!isOlder(undefined));
  assert(!isOlder({ ...base, last_commit: null }));
  assert(!isOlder({ ...base, last_write: 100 }));
  assert(!isOlder({ ...base, last_commit: 101 }));
  assert(!isOlder({ ...base, rating: "low" }));
  assert(isOlder(base));
  assert(isOlder({ ...base, last_commit: null, last_write: 99 }));
});

test("stale, unchecked, mismatched, ungrouped and repeated IDs cannot create duplicates", () => {
  const { projects, observed, add } = fixture();
  const one = add("one", groupA);
  projects.push(one);
  add("stale", groupA).stale = true;
  add("missing", groupA);
  delete observed.missing;
  add("wrong", groupA);
  observed.wrong.id = "another";
  add("mismatch", groupA, { id: "another" });
  for (const remote of ["no_origin", "no_remote", "local", "unknown"]) {
    add(remote, groupA, {}, { remote });
  }
  for (const key of [null, "", "not/an/opaque/key"]) {
    add("x" + key, key);
    add("y" + key, key);
  }
  assert.deepEqual(duplicateGroups(projects, observed, false), []);
  add("other", groupA);
  assert.deepEqual(ids(duplicateGroups(projects, observed, false)), [["one", "other"]]);
  assert.deepEqual(duplicateGroups([one], observed, false), []);
});

test("age narrowing preserves a lone older member and its full in-scope count", () => {
  const { projects, observed, add } = fixture();
  add("past", groupA, { last_write: 30 });
  add("recent", groupA, { last_commit: 125, staged: true });
  add("undated", groupA);
  add("recent-2", groupB, { last_commit: 120 });
  add("undated-2", groupB);
  add("singleton", groupC, { last_write: 5 });
  const groups = duplicateGroups(projects, observed, true);
  assert.deepEqual(ids(groups), [["past"]]);
  assert.equal(groups[0].total, 3);
  assert.equal(groups[0].key, groupA);
});

test("visible changes precede local history, then oldest known dates and stable paths", () => {
  const { projects, observed, add } = fixture();
  add("undated", groupA);
  add("old", groupA, { last_write: 10 });
  add("stashed", groupB, { last_commit: 55 }, { stashes: 2 });
  add("upstream", groupB, {}, { missing_upstream: 1 });
  add("local", groupB, { last_write: 40 }, { local_commits: 1 });
  add("later", groupC, { last_write: 80, staged: true }, {}, "Z");
  add("first", groupC, { last_commit: 80, untracked: true }, {}, "A");
  add("drift", groupC, { last_commit: 90, unstaged: true });
  add("earliest", groupC, { last_write: 1 });
  const before = structuredClone({ projects, observed });
  const expected = [
    ["first", "later", "drift", "earliest"],
    ["local", "stashed", "upstream"],
    ["old", "undated"],
  ];
  assert.deepEqual(ids(duplicateGroups(projects, observed, false)), expected);
  assert.deepEqual(ids(duplicateGroups([...projects].reverse(), observed, false)), expected);
  assert.deepEqual({ projects, observed }, before);
});

test("group order follows visible rows, and equal paths fall back to stable IDs", () => {
  const { projects, observed, add } = fixture();
  add("b", groupA, { last_write: 60 }, {}, "same");
  add("a", groupB, { last_write: 60 }, {}, "same");
  add("new", groupA, { last_write: 120, staged: true });
  add("unknown", groupB);
  assert.deepEqual(ids(duplicateGroups(projects, observed, false)), [
    ["new", "b"], ["a", "unknown"],
  ]);
  assert.deepEqual(ids(duplicateGroups(projects, observed, true)), [["a"], ["b"]]);
});
