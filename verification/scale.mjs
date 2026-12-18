// Native Windows walkthrough. Build the CLI and WebView2 desktop before running.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  utimesSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:net";
import { join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

assert.equal(process.platform, "win32", "Requires Windows and WebView2");
const count = 36;
const sandbox = mkdtempSync(join(process.env.USERPROFILE, "pa-scale-"));
const home = join(sandbox, "state");
const root = join(sandbox, "Studio café");
const bin = resolve("target/debug/projectarium");
const env = {
  ...Object.fromEntries(
    Object.entries(process.env).filter(([key]) => !/^GIT_/i.test(key)),
  ),
  PROJECTARIUM_HOME: home,
  WEBVIEW2_USER_DATA_FOLDER: join(sandbox, "webview"),
};
const gitEnv = {
  ...env,
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_CONFIG_GLOBAL: "NUL",
  GIT_ALLOW_PROTOCOL: "",
  GIT_COMMITTER_DATE: "2014-02-01T12:00:00Z",
  GIT_AUTHOR_DATE: "2014-02-01T12:00:00Z",
};
const cli = (...args) =>
  JSON.parse(
    execFileSync(bin, args, {
      env,
      windowsHide: true,
      encoding: "utf8",
      timeout: 180000,
    }),
  );
const pair = ["QueueOne", "QueueTwo"].map((name) => join(root, name));

function fixtures() {
  for (let i = 0; i < count; i++) {
    const dir = pair[i] ?? join(root, "Studio-" + i);
    mkdirSync(dir, { recursive: true });
    const git = (...args) =>
      execFileSync(
        "git",
        [
          "-C",
          dir,
          "-c",
          "user.name=Fixture",
          "-c",
          "user.email=test@example.invalid",
          "-c",
          "core.hooksPath=/dev/null",
          "-c",
          "core.autocrlf=false",
          "-c",
          "commit.gpgsign=false",
          ...args,
        ],
        { env: gitEnv, windowsHide: true, timeout: 15000 },
      );
    git("init", "-q");
    const readme = join(dir, "README.md");
    const term = i < 2 ? "queueprobe" : i === 2 ? "singleprobe" : "other";
    writeFileSync(readme, "# Example " + i + "\n" + term + "\n");
    utimesSync(readme, 1391256000, 1391256000);
    git("add", "README.md");
    git("commit", "-qm", "Synthetic project");
    if (i === 2) writeFileSync(join(dir, "uncommitted.txt"), "Local work");
  }
}

function digest() {
  const hash = createHash("sha256");
  for (const name of readdirSync(root, { recursive: true }).sort()) {
    const entry = join(root, name);
    hash.update(JSON.stringify([name, statSync(entry).size]));
    if (statSync(entry).isFile()) hash.update(readFileSync(entry));
  }
  return hash.digest("hex");
}

async function wait(probe, label, timeout = 30000) {
  const deadline = performance.now() + timeout;
  while (performance.now() < deadline) {
    const value = await probe();
    if (value) return value;
    await delay(35);
  }
  throw Error("Timed out waiting for " + label);
}

async function desktop() {
  const server = createServer();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const port = server.address().port;
  await new Promise((ok) => server.close(ok));
  env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=" + port;
  const opened = performance.now();
  const child = spawn(bin + "-desktop", [], { env, windowsHide: true });
  let socket;
  try {
    const tab = await wait(async () => {
      if (child.exitCode !== null) throw Error("Desktop closed before launch");
      const pages = await fetch("http://127.0.0.1:" + port + "/json/list")
        .then((r) => r.json())
        .catch(() => []);
      return pages.find(
        (p) => p.type === "page" && p.url.includes("tauri.localhost"),
      );
    }, "isolated desktop WebView2");
    socket = new WebSocket(tab.webSocketDebuggerUrl);
    await new Promise((ok, fail) => {
      socket.onopen = ok;
      socket.onerror = fail;
    });
    let seq = 0;
    // Commands are serialized so a disconnected window cannot stall the run.
    function evaluate(expression) {
      return new Promise((ok, fail) => {
        const id = ++seq;
        const timer = setTimeout(() => fail(Error("WebView2 stalled")), 15000);
        socket.onmessage = ({ data }) => {
          const reply = JSON.parse(data);
          if (reply.id !== id) return;
          clearTimeout(timer);
          if (reply.error || reply.result.exceptionDetails)
            fail(Error("Desktop evaluation failed for " + expression));
          else ok(reply.result.result.value);
        };
        socket.send(
          JSON.stringify({
            id,
            method: "Runtime.evaluate",
            params: { expression, returnByValue: true },
          }),
        );
      });
    }
    const until = (expression, label, timeout) =>
      wait(() => evaluate(expression), label, timeout);
    const el = (test) => "document.querySelector('[data-testid=" + test + "]')";
    async function press(test) {
      const target = el(test);
      await until(
        target + "?.matches(':not(:disabled)') && " + target + ".offsetWidth",
        test,
      );
      await evaluate(target + ".click()");
    }
    const coverage = () => evaluate(el("coverage") + "?.textContent || ''");
    const checked = async () => {
      const fields = (await coverage()).match(/(\d+) of (\d+) checked/);
      return fields && +fields[2] === count ? +fields[1] : null;
    };
    async function search(value, expected) {
      const start = performance.now();
      await evaluate(
        "(()=>{const el=document.querySelector('input[type=search]');" +
          "Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(el," +
          JSON.stringify(value) +
          ");el.dispatchEvent(new Event('input',{bubbles:true}))})()",
      );
      await until(
        "document.querySelectorAll('.card').length===" + expected,
        "filtered cards",
      );
      return Math.round(performance.now() - start);
    }
    const scanDone = await wait(
      async () => {
        if ((await checked()) === null) return false;
        return (
          (await evaluate(
            "!document.querySelector('[role=status]') && document.querySelector('nav button small')?.textContent==='complete'",
          )) && performance.now()
        );
      },
      "desktop refresh and catalog",
      180000,
    );
    await until(
      "document.querySelector('.observations .coverage')?.textContent.startsWith('Checking ')",
      "background workers started",
      120000,
    );
    const checking = performance.now();
    const partial = await wait(
      async () => {
        const n = await checked();
        return n > 0 && n < count ? n : false;
      },
      "partial automatic coverage",
      120000,
    );
    const timings = [];
    for (const [query, expected] of [
      ["singleprobe", 1],
      ["queueprobe", 2],
      ["", count],
    ]) {
      timings.push(await search(query, expected));
    }
    const after = await wait(checked, "coverage after clearing search");
    assert(
      after >= partial && after < count,
      "Search must finish during automatic checks",
    );
    const activity = async (value) =>
      evaluate(
        "(()=>{const filter=" +
          el("activity-filter") +
          ";filter.value=" +
          JSON.stringify(value) +
          ";filter.dispatchEvent(new Event('change',{bubbles:true}))})()",
      );
    await activity("unchecked");
    await press("select-all");
    const selected = () =>
      evaluate("parseInt(" + el("selected-count") + "?.textContent || '0')");
    const pending = await selected();
    assert(pending > 0 && pending < count);
    await wait(
      async () => (await selected()) < pending,
      "background check drops hidden selections",
    );
    assert(
      await evaluate(
        "document.querySelectorAll('.card').length===parseInt(" +
          el("selected-count") +
          ".textContent)",
      ),
    );
    await activity("");
    await press("notice-local");
    await press("select-all");
    const initialSelection = await evaluate(
      el("selected-count") + ".textContent",
    );
    assert(
      parseInt(initialSelection) > 0 && parseInt(initialSelection) < count,
    );
    await wait(
      async () => (await checked()) === count,
      "all automatic checks",
      240000,
    );
    const complete = performance.now();
    assert.equal(
      await evaluate(el("selected-count") + ".textContent"),
      initialSelection,
    );
    assert.equal(
      await evaluate(
        "document.querySelectorAll('[data-testid=compare-copy]').length",
      ),
      count,
    );
    await press("notice-local");
    await until(
      "!" + el("selected-count"),
      "leaving comparison clears selection",
    );
    console.log("Automatic desktop checks", {
      projects: count,
      launchToCompleteMs: Math.round(complete - opened),
      refreshToCompleteMs: Math.round(complete - scanDone),
      checkingToCompleteMs: Math.round(complete - checking),
      searchToCardsMs: timings,
      checkedBefore: partial,
      checkedAfter: after,
    });
    await evaluate(
      "document.querySelector('.toggle-list[aria-expanded=false]')?.click()",
    );
    await until(
      "!!" + el("notice-local") + " && !!" + el("notice-quiet"),
      "both priorities",
    );
    assert(
      await evaluate(
        "!!(" +
          el("notice-local") +
          ".compareDocumentPosition(" +
          el("notice-quiet") +
          ") & Node.DOCUMENT_POSITION_FOLLOWING)",
      ),
      "Local work should precede quiet projects",
    );

    await evaluate(
      "(()=>{const rank=document.querySelector('.observations select');rank.value='count';rank.dispatchEvent(new Event('change',{bubbles:true}))})()",
    );
    await until(
      "document.querySelector('.ranked button')?.dataset.testid==='notice-local'",
      "largest group first",
    );
    assert(
      await evaluate(
        "(()=>{const box=s=>document.querySelector(s).getBoundingClientRect();return box('.observations').left>=box('.results').right && box('.observations').bottom<=box('article').top && box('article').height>box('.observations').height && box('.selection').right<=box('.observations').left})()",
      ),
      "Observations share the right pane with details",
    );
    await evaluate("document.querySelector('.toggle-list').click()");
    await until(
      "!document.querySelector('.ranked') && !!document.querySelector('article h1')",
      "collapse list without hiding details",
    );
    await evaluate("document.querySelector('.toggle-list').click()");
    await press("select-all");
    await until(
      "document.querySelectorAll('select[aria-label=\"Cleanup review group\"] option').length===2",
      "two bounded cleanup groups",
    );
    assert.equal(
      await evaluate(el("selected-count") + ".textContent"),
      count + " selected",
    );
    await search("queueprobe", 2);
    await until("!" + el("selected-count"), "filter clears previous selection");
    const shown = await evaluate(
      "[...document.querySelectorAll('.card')].map(c=>c.title)",
    );
    assert.deepEqual(shown.sort(), [...pair].sort());
    await press("select-all");
    await until(
      "/\\b2\\b/.test(" + el("selected-count") + "?.textContent)",
      "two selected",
    );
    await press("batch-cleanup");
    await press("preview-artifacts");
    await until(
      "document.querySelectorAll('[data-testid=preview-report] .inspection').length===2",
      "two cleanup inspections",
    );
    const scope = await evaluate(el("preview-report") + ".textContent");
    assert(
      pair.every((path) => scope.includes(path)),
      "Cleanup review must include only the filtered pair",
    );
    await press("close-report");
    await until(
      "!document.querySelector('dialog[open]')",
      "dismissed cleanup preview",
    );
    await press("batch-archive");
    const source = async () => {
      await until("!!" + el("archive-apply"), "archive confirmation");
      const path = await evaluate(
        "document.querySelector('dialog[open] dl code')?.textContent",
      );
      assert(
        pair.includes(path),
        "Archive draft must belong to selected fixtures",
      );
      return path;
    };
    const first = await source();
    assert(!readdirSync(home).some((name) => name.startsWith("archive-")));
    assert(
      !readdirSync(home).includes("Archives") ||
        !readdirSync(join(home, "Archives")).some((name) =>
          name.startsWith("archive-"),
        ),
    );
    await press("archive-apply");
    await until(
      "!!" + el("archive-receipt"),
      "verified archive receipt",
      90000,
    );
    const receiptText = await evaluate(el("archive-receipt") + ".textContent");
    await press("archive-close");
    const second = await source();
    assert.notEqual(first, second);
    await press("archive-close");
    await until(
      el("queue-summary") + "?.textContent.includes('1 of 2 archived')",
      "one archive in summary",
    );
    const outcomes = await evaluate(
      "[...document.querySelectorAll('[data-testid=queue-result]')].map(el=>el.textContent)",
    );
    assert.equal(outcomes.length, 2);
    assert(outcomes[0].includes(first) && outcomes[0].includes("Archived"));
    assert(outcomes[1].includes(second) && outcomes[1].includes("No receipt"));
    await press("queue-done");
    await until(
      "!document.querySelector('dialog[open]')",
      "closed archive queue",
    );
    const archives = join(home, "Archives");
    const bundles = readdirSync(archives).filter((name) =>
      name.startsWith("archive-"),
    );
    assert.equal(
      bundles.length,
      1,
      "Skipped checkout must not produce an archive",
    );
    const bundle = join(archives, bundles[0]);
    const receipt = JSON.parse(
      readFileSync(join(bundle, "receipt.json"), "utf8"),
    );
    assert.equal(receipt.source, first);
    const zip = readFileSync(join(bundle, "project.zip"));
    assert.equal(receipt.bytes, zip.length);
    assert.equal(
      receipt.sha256,
      createHash("sha256").update(zip).digest("hex"),
    );
    assert(receiptText.includes(first) && receiptText.includes(receipt.sha256));
    assert(!readdirSync(home).some((name) => name.startsWith("quarantine-")));
    console.log(
      "Priority order, two filtered previews, one verified archive and one skipped OK",
    );
  } finally {
    socket?.close();
    child.kill();
    await delay(900);
  }
}

try {
  fixtures();
  const before = digest();
  cli("add", root);
  const start = performance.now();
  const events = cli("scan");
  const coldMs = Math.round(performance.now() - start);
  assert(events.length === 1 && events[0].outcome === "complete");
  assert.equal(cli("search").length, count);
  console.log("Cold CLI scan", { coldMs, ...events[0].counters });
  await desktop();
  assert.equal(
    digest(),
    before,
    "Source paths and SHA-256 must remain unchanged",
  );
  console.log("All source hashes unchanged");
} finally {
  rmSync(sandbox, { recursive: true, maxRetries: 10, retryDelay: 300 });
}
