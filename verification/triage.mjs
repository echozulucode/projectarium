import assert from "node:assert/strict";
import { test } from "node:test";
import {
  ageSignal,
  duplicateGroups,
  isOlder,
  lastSignal,
} from "../ui/triage.ts";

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
      activity: {
        id,
        rating: "dormant",
        since: 100,
        recent_paths: 0,
        confidence: "high",
        ...activity,
      },
    };
    return project;
  }
  return { projects, observed, add };
}

const ids = (groups) => groups.map((g) => g.items.map((p) => p.candidate.id));

test("older requires the latest known date strictly before the window", () => {
  const base = {
    rating: "dormant",
    since: 100,
    last_commit: 80,
    recent_paths: 0,
  };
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

test("uncommitted review projects can be older without a human activity claim", () => {
  const review = {
    rating: "review",
    confidence: "limited",
    since: 100,
    recent_paths: 0,
    last_commit: null,
    last_write: null,
    folder_modified: 15,
  };
  assert.equal(ageSignal(undefined), null);
  assert.equal(lastSignal(review), null);
  assert.equal(ageSignal(review), 15);
  assert(isOlder(review));
  assert(isOlder({ ...review, last_write: 90, folder_modified: 150 }));
  assert.equal(ageSignal({ ...review, last_commit: 120 }), 120);
  for (const patch of [
    { folder_modified: null },
    { folder_modified: 100 },
    { recent_paths: 1 },
    { last_write: 101, last_commit: 2 },
    { last_commit: 100, last_write: 1 },
    { recent_paths: null, last_commit: 5 },
    { confidence: "unknown", last_write: 8 },
    { rating: "unknown" },
    { rating: "active" },
  ]) {
    assert(!isOlder({ ...review, ...patch }), JSON.stringify(patch));
  }
  assert.equal(ageSignal({ ...review, recent_paths: null }), null);
  assert.equal(ageSignal({ ...review, rating: "unknown" }), null);
});

test("older duplicates use the folder estimate only when no real date exists", () => {
  const { projects, observed, add } = fixture();
  add("real", groupA, { last_write: 70, folder_modified: 10 });
  add("estimate", groupA, { rating: "review", folder_modified: 50 });
  add("uncertain", groupA, { rating: "unknown", folder_modified: 1 });
  const groups = duplicateGroups(projects, observed, true);
  assert.deepEqual(ids(groups), [["estimate", "real"]]);
  assert.equal(groups[0].total, 3);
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
  assert.deepEqual(ids(duplicateGroups(projects, observed, false)), [
    ["one", "other"],
  ]);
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
  assert.deepEqual(
    ids(duplicateGroups([...projects].reverse(), observed, false)),
    expected,
  );
  assert.deepEqual({ projects, observed }, before);
});

test("group order follows visible rows, and equal paths fall back to stable IDs", () => {
  const { projects, observed, add } = fixture();
  add("b", groupA, { last_write: 60 }, {}, "same");
  add("a", groupB, { last_write: 60 }, {}, "same");
  add("new", groupA, { last_write: 120, staged: true });
  add("unknown", groupB);
  assert.deepEqual(ids(duplicateGroups(projects, observed, false)), [
    ["new", "b"],
    ["a", "unknown"],
  ]);
  assert.deepEqual(ids(duplicateGroups(projects, observed, true)), [
    ["a"],
    ["b"],
  ]);
});
