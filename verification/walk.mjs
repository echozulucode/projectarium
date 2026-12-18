import { baselineHashes } from "./retained.mjs";
import { execFileSync, spawn } from "node:child_process";
import {
  existsSync,
  utimesSync,
  mkdtempSync,
  mkdirSync,
  writeFileSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
} from "node:fs";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { setTimeout as delay } from "node:timers/promises";
import { createServer } from "node:net";

const dir = mkdtempSync(
  join(
    process.platform === "win32" ? process.env.USERPROFILE : tmpdir(),
    "pa-check-",
  ),
);
const env = {
  ...process.env,
  PROJECTARIUM_HOME: join(dir, "state"),
  WEBVIEW2_USER_DATA_FOLDER: join(dir, "view"),
};
// Keep fixture setup independent from any ambient repository or hooks.
const gitEnv = Object.fromEntries(
  Object.entries(env).filter(([key]) => !/^GIT_/i.test(key)),
);
gitEnv.GIT_CONFIG_GLOBAL = process.platform === "win32" ? "NUL" : "/dev/null";
gitEnv.GIT_CONFIG_NOSYSTEM = "1";
const interrupted = process.argv.includes("--interrupted");
const retained = interrupted || process.argv.includes("--retained");
const upgrade = retained || process.argv.includes("--upgrade");
const baseline = retained ? "0.2.0" : "0.1.0";
const candidate = "0.2.1";
const removal = upgrade || process.argv.includes("--removal");
let installDir = join(dir, "Installed Projectarium");
let exe = upgrade
  ? join(installDir, "projectarium")
  : resolve("target/debug/projectarium");
function install(version, interrupt = false) {
  assert.equal(process.platform, "win32");
  const setup = resolve(
    interrupt ? "target/fault-fixtures/interrupt-publish.exe" : "target/packages/Projectarium-" + version + "-x64-setup.exe",
  );
  assert(existsSync(setup));
  if (retained && version === baseline) {
    assert.equal(fileHash(setup), baselineHashes.setup,
      "Expected the retained PA-5.2 installer, not a freshly rebuilt baseline");
  }
  assert.equal(
    fileHash(setup),
    readFileSync(setup + ".sha256", "ascii")
      .trim()
      .split(/\s+/)[0],
  );
  assert(installDir.startsWith(dir + "\\") && !installDir.includes('"'));
  // NSIS requires a final unquoted /D, even with spaces. Only argv[0] is quoted.
  const launch = () => execFileSync(setup, ["/S", "/D=" + installDir], {
    env,
    argv0: '"' + setup + '"',
    windowsVerbatimArguments: true,
    windowsHide: true,
    timeout: 120000,
  });
  if (interrupt) {
    assert.throws(launch, (err) => err.status === 73);
    assert(existsSync(join(installDir, ".projectarium-setup")));
    return;
  }
  launch();
  assert.equal(
    readFileSync(join(installDir, "version.txt"), "utf8").trim(),
    version,
  );
  if (retained && version === baseline) {
    assert.equal(fileHash(exe + ".exe"), baselineHashes["projectarium.exe"]);
    assert.equal(fileHash(exe + "-desktop.exe"), baselineHashes["projectarium-desktop.exe"]);
    return;
  }
  for (const suffix of [".exe", "-desktop.exe"])
    assert.equal(
      fileHash(exe + suffix),
      fileHash(resolve("target/packages", version, "projectarium" + suffix)),
    );
}
const fileHash = (path) =>
  createHash("sha256").update(readFileSync(path)).digest("hex");
function treeHash(root) {
  const h = createHash("sha256");
  for (const name of readdirSync(root, { recursive: true }).sort()) {
    const path = join(root, name);
    h.update(
      JSON.stringify([name, statSync(path).isFile() ? fileHash(path) : null]),
    );
  }
  return h.digest("hex");
}
function durableState() {
  const home = env.PROJECTARIUM_HOME;
  const checkouts = readdirSync(home).filter((n) => n.startsWith("checkout-"));
  assert.equal(checkouts.length, 1);
  const archives = join(home, "Archives");
  const bundles = readdirSync(archives).filter((n) => n.startsWith("archive-"));
  assert.equal(bundles.length, 1);
  const bundle = join(archives, bundles[0]);
  const checkout = join(home, checkouts[0]);
  return {
    key: fileHash(join(home, "origin.key")),
    roots: fileHash(join(home, "roots.json")),
    journal: fileHash(join(checkout, "receipt.json")),
    zip: fileHash(join(bundle, "project.zip")),
    receipt: fileHash(join(bundle, "receipt.json")),
    manifest: fileHash(join(bundle, "manifest.json")),
    quarantine: treeHash(join(checkout, "project")),
    keeper: treeHash(join(a, "Keeper")),
  };
}
const run = (...args) =>
  JSON.parse(
    execFileSync(exe, args, { env, encoding: "utf8", windowsHide: true }),
  );
const a = join(dir, "Studio α"),
  b = join(dir, "Projects 二");
const triage = process.argv.includes("--triage");
// [root, checkout, origin, days since write, days since commit]
const triageCases = [
  [a, "Zephyr sandbox", "zephyr", 1, 4],
  [b, "Zephyr stable", "zephyr", 900, 910],
  [a, "Zephyr original", "zephyr", 1800, 750],
  [b, "Atlas prototype", "atlas", 1200, 1500],
  [a, "Atlas studio", "atlas", 2, 3],
  [a, "Atlas mobile", "atlas", 3, 900],
  [b, "Atlas release", "atlas", 900, 5],
  [a, "Independent", "solo", 600, 800],
  [b, "Private notes", null, 2, 2],
];
const repo = join(a, "Lunar & Co"),
  work = join(b, "Side branch"),
  notes = join(b, "Notes");
const hidden = join(repo, "reference", "secret");
function git(path, ...args) {
  mkdirSync(path, { recursive: true });
  execFileSync(
    "git",
    [
      "-C",
      path,
      "-c",
      "user.name=Fixture",
      "-c",
      "user.email=test@example.invalid",
      "-c",
      "commit.gpgsign=false",
      "-c",
      "core.hooksPath=/dev/null",
      ...args,
    ],
    { env: gitEnv, windowsHide: true },
  );
}
function doc(path, body) {
  mkdirSync(path, { recursive: true });
  writeFileSync(join(path, "README.md"), body);
}
function digest() {
  const h = createHash("sha256");
  for (const base of [a, b])
    for (const name of readdirSync(base, { recursive: true }).sort()) {
      const p = join(base, name);
      h.update(name);
      if (statSync(p).isFile()) h.update(readFileSync(p));
    }
  return h.digest("hex");
}
async function wait(fn, label) {
  for (let i = 0; i < (removal ? 1200 : 200); i++) {
    const result = await fn();
    if (result) return result;
    await delay(75);
  }
  throw Error("Timeout waiting for " + label);
}
async function triageWalk(rows, command, evaluate, until) {
  const el = id => "document.querySelector('[data-testid=" + id + "]')";
  const press = async id => {
    await until(el(id) + "?.matches(':not(:disabled)')");
    await evaluate(el(id) + ".click()");
  };
  const ids = triageCases.map(([root, name]) =>
    rows.find(r => r.candidate.path === join(root, name)).candidate.id,
  );
  const groups = async expected => {
    const count = expected.flat().length;
    await until("document.querySelectorAll('[data-testid=duplicate-copy]').length===" + count);
    const shown = await evaluate(`Array.from(document.querySelectorAll('[data-testid=duplicate-group]'),
      g => Array.from(g.querySelectorAll('[data-testid=duplicate-copy]'), c => c.dataset.checkout))`);
    assert.deepEqual(shown.map(g => [...g].sort()), expected.map(g => g.map(i => ids[i]).sort()));
    assert(await evaluate(`Array.from(document.querySelectorAll('[data-testid=duplicate-copy]'))
      .every(c => c.innerText.includes('Last write') && c.innerText.includes('Last commit'))`));
    return shown;
  };
  const layout = async (view, width) => {
    await command("Emulation.setDeviceMetricsOverride", {
      width, height: 800, deviceScaleFactor: 1, mobile: false,
    });
    await until("innerWidth===" + width);
    await delay(200);
    assert(await evaluate("document.documentElement.scrollWidth<=innerWidth"),
      view + " overflow at " + width);
    if (process.env.PA_TRIAGE_CAPTURE !== "1") return;
    // Replace only the disposable path prefix during capture. Never save a
    // screenshot if a current profile or an unmasked fixture path is visible.
    try {
      assert(await evaluate(`(() => {
        const prefix = ${JSON.stringify(dir)};
        const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
        window.masked = [];
        while (walker.nextNode()) {
          const node = walker.currentNode;
          if (!node.data.includes(prefix)) continue;
          window.masked.push([node, node.data]);
          node.data = node.data.replaceAll(prefix, ${JSON.stringify("D:\\Projects")});
        }
        const text = document.body.innerText.toLowerCase();
        return !text.includes('pa-check-') && !text.includes(${JSON.stringify(process.env.USERPROFILE.toLowerCase())});
      })()`), "Fixture prefix remained visible");
      const image = await command("Page.captureScreenshot", { format: "png" });
      writeFileSync(resolve("target", "triage-" + view + "-" + width + ".png"),
        Buffer.from(image.data, "base64"));
    } finally {
      await evaluate("window.masked.forEach(([node, original]) => node.data = original);delete window.masked");
    }
  };
  const all = async () => {
    await press("all-projects");
    await until("document.querySelectorAll('.card').length===" + ids.length);
    assert(!await evaluate("!!" + el("selected-count")));
  };
  await until(el("coverage") + "?.innerText.includes('" + ids.length + " of " + ids.length + " checked')");
  await press("duplicates");
  const ordered = await groups([[0, 1, 2], [3, 4, 5, 6]]);
  assert.equal(ordered[0][0], ids[0], "Changed copy should appear first");
  for (const width of [1220, 940]) await layout("duplicates", width);
  await press("older-only");
  await until(el("older-only") + "?.getAttribute('aria-pressed')==='true'");
  // Without the changed copy, the oldest Atlas copy now sorts first.
  await groups([[3], [1, 2]]);
  assert.deepEqual(await evaluate(`Array.from(document.querySelectorAll('[data-testid=duplicate-group]'),
    g => g.querySelector('strong').innerText)`), ["1 of 4 checkouts", "2 of 3 checkouts"]);
  await evaluate("document.querySelectorAll('[data-testid=group-select]')[1].click()");
  await until(el("selected-count") + "?.textContent.trim()==='2 selected'");
  await press("batch-cleanup");
  await press("preview-artifacts");
  await until("document.querySelectorAll('[data-testid=preview-report] .inspection').length===2");
  const report = await evaluate(el("preview-report") + ".textContent");
  triageCases.forEach(([root, name], i) =>
    assert.equal(report.includes(join(root, name)), i === 1 || i === 2, name));
  await press("close-report");
  await until("!document.querySelector('dialog[open]')");
  await all();
  await press("older");
  await until("document.querySelectorAll('.card').length===4");
  assert.deepEqual(await evaluate("Array.from(document.querySelectorAll('.card'), c => c.dataset.checkout)"),
    [3, 1, 2, 7].map(i => ids[i]), "Sort oldest first by latest write or commit");
  for (const width of [1220, 940]) await layout("older", width);
  await all();
  console.log("Native triage at 1220 and 940: dirty group first, older copies only, scoped cleanup preview, oldest-first cards and reset OK");
}
async function desktop(rows, assessment, reopened = false) {
  const server = createServer();
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const port = server.address().port;
  await new Promise((ok) => server.close(ok));
  env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=" + port;
  const child = spawn(exe + "-desktop", [], { env, windowsHide: true });
  const exited = new Promise((resolve) => child.once("exit", resolve));
  let startError;
  child.once("error", (error) => {
    startError = error;
  });
  let ws;
  try {
    const tab = await wait(async () => {
      if (startError) throw startError;
      if (child.exitCode !== null)
        throw Error("Desktop exited before WebView2 attached");
      const pages = await fetch("http://127.0.0.1:" + port + "/json/list")
        .then((r) => r.json())
        .catch(() => []);
      return pages.find(
        (x) => x.type === "page" && x.url.includes("tauri.localhost"),
      );
    }, "native webview");
    ws = new WebSocket(tab.webSocketDebuggerUrl);
    await new Promise((ok, no) => {
      ws.onopen = ok;
      ws.onerror = no;
    });
    let seq = 0;
    function command(method, params) {
      return new Promise((ok, no) => {
        ws.onmessage = (e) => {
          const msg = JSON.parse(e.data);
          if (msg.id !== seq) return;
          if (msg.error || msg.result.exceptionDetails)
            return no(Error("Failed " + method + ": " + (params.expression ?? msg.error?.message)));
          ok(msg.result);
        };
        ws.send(
          JSON.stringify({
            id: ++seq,
            method,
            params,
          }),
        );
      });
    }
    const evaluate = async (expression) =>
      (await command("Runtime.evaluate", { expression, returnByValue: true })).result.value;
    const until = (expr) => wait(() => evaluate(expr), expr);
    const click = (label) =>
      evaluate(
        "[...document.querySelectorAll('button')].find(b=>b.offsetWidth&&b.innerText.trim()===" +
          JSON.stringify(label) +
          ").click()",
      );
    const filter = (selector, value) =>
      evaluate(
        "(()=>{const el=document.querySelector(" +
          JSON.stringify(selector) +
          ");Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el),'value').set.call(el," +
          JSON.stringify(value) +
          ");el.dispatchEvent(new Event(el.tagName==='SELECT'?'change':'input',{bubbles:true}))})()",
      );
    if (triage) {
      await triageWalk(rows, command, evaluate, until);
      return;
    }
    if (removal) {
      const el = (id) => "document.querySelector('[data-testid=" + id + "]')";
      const ready = async (id) =>
        wait(async () => {
          const problem = await evaluate(
            "document.querySelector('dialog[open] [role=alert]')?.innerText",
          );
          if (problem) throw Error(problem);
          return evaluate(el(id) + "?.matches(':not(:disabled)')");
        }, id);
      const press = async (id) => {
        await ready(id);
        await evaluate(el(id) + ".click()");
      };
      await until(
        "document.querySelectorAll('.card').length===" +
          (reopened ? 1 : 2) +
          " && !document.querySelector('[role=status]')",
      );
      const original = rows.find((row) => row.candidate.path === repo).candidate
        .id;
      const keeper = rows.find((row) => row.candidate.path !== repo).candidate
        .id;
      if (upgrade) {
        await press("settings");
        await ready("months");
        if (!reopened) {
          await filter("[data-testid=months]", "12");
          await filter("[data-testid=workers]", "2");
          await press("save-settings");
        } else {
          assert.equal(await evaluate(el("months") + ".value"), "12");
          assert.equal(await evaluate(el("workers") + ".value"), "2");
          await evaluate(
            "document.querySelector('dialog.preferences button[type=button]').click()",
          );
        }
        await until("!document.querySelector('dialog.preferences')");
      }
      if (reopened) {
        assert.equal(
          await evaluate("document.querySelector('.card').dataset.checkout"),
          keeper,
        );
        assert(!existsSync(repo));
        const [archive] = run("archives");
        await press("archive-history");
        await ready("archive-receipt");
        const text = await evaluate(el("archive-receipt") + ".textContent");
        assert(text.includes(archive.id) && text.includes(archive.sha256));
        await press("archive-restore");
        await press("restore-confirm");
        await ready("restore-result");
        const restored = await evaluate(
          el("restore-result") + ".querySelector('code').textContent",
        );
        assert(restored.startsWith(env.PROJECTARIUM_HOME + "\\"));
        assert.equal(treeHash(restored), durableState().quarantine);
        assert(!existsSync(repo));
        await press("archive-close");
      } else {
        await evaluate(
          "[...document.querySelectorAll('.card')].find(b=>b.dataset.checkout===" +
            JSON.stringify(original) +
            ").click()",
        );
        await until(
          "document.querySelector('article code')?.textContent===" +
            JSON.stringify(repo),
        );
        if (upgrade) {
          await press("review-cleanup");
          await press("preview-artifacts");
          await ready("preview-report");
          assert(
            (await evaluate(el("preview-report") + ".textContent")).includes(
              repo,
            ),
          );
          await press("close-report");
        }
        await press("archive-start");
        await press("archive-apply");
        await ready("archive-receipt");
        await press("archive-close");
        await press("removal-start");
        await ready("removal-keeper");
        assert(await evaluate(el("removal-review") + ".disabled"));
        await filter("[data-testid=removal-keeper]", keeper);
        await press("removal-review");
        await ready("removal-confirm");
        const text = await evaluate(
          "document.querySelector('dialog.removal').textContent",
        );
        assert(
          rows.every((row) => text.includes(row.candidate.path)) &&
            text.includes("project.zip"),
        );
        await filter("[data-testid=removal-confirm]", "wrong phrase");
        assert(await evaluate(el("removal-apply") + ".disabled"));
        assert(existsSync(repo));
        await filter(
          "[data-testid=removal-confirm]",
          await evaluate(el("removal-phrase") + ".textContent"),
        );
        await press("removal-apply");
        await ready("removal-receipt");
        assert(!existsSync(repo));
        assert(existsSync(join(a, "Keeper")));
        await press("removal-close");
        await until(
          "document.querySelectorAll('.card').length===1 && !document.querySelector('[role=status]')",
        );
        if (upgrade) {
          console.log(
            "Installed baseline preferences, preview, archive and quarantine OK",
          );
          return;
        }
      }
      await press("checkout-history");
      await press("recover-review");
      assert(!existsSync(repo));
      await press("recover-confirm");
      await ready("removal-receipt");
      assert(
        (await evaluate(el("removal-receipt") + ".textContent")).includes(
          "restored",
        ),
      );
      assert(existsSync(repo));
      await press("removal-close");
      await until(
        "document.querySelectorAll('.card').length===2 && !document.querySelector('[role=status]')",
      );
      console.log(
        "Native full ZIP, explicit keeper and phrase, quarantine, checkout history and recovery OK",
      );
      return;
    }
    if (process.argv.includes("--observations")) {
      const clickTest = async (name) => {
        const elem =
          "document.querySelector('[data-testid=" + name + "]:not(:disabled)')";
        await until("!!" + elem);
        await evaluate(elem + ".click()");
      };
      await until(
        "document.querySelector('[data-testid=coverage]')?.innerText.includes('6 of 6 checked')",
      );
      await clickTest("settings");
      await until(
        "!!document.querySelector('dialog.preferences[open] [data-testid=archive-location]')?.textContent",
      );
      assert.equal(
        await evaluate(
          "document.querySelector('[data-testid=archive-location]').textContent",
        ),
        join(env.PROJECTARIUM_HOME, "Archives"),
      );
      assert.equal(
        await evaluate("document.querySelector('[data-testid=months]').value"),
        reopened ? "12" : "6",
      );
      assert.equal(
        await evaluate("document.querySelector('[data-testid=workers]').value"),
        reopened ? "2" : "3",
      );
      if (reopened) {
        assert.equal(
          await evaluate("document.querySelectorAll('.card').length"),
          6,
        );
        assert.equal(
          await evaluate(
            "document.querySelector('[data-testid=activity-filter]').value",
          ),
          "",
        );
        console.log(
          "Settings persisted across desktop restart with all projects visible",
        );
        return;
      }
      await filter("[data-testid=months]", "0");
      assert(
        await evaluate(
          "document.querySelector('[data-testid=save-settings]').disabled",
        ),
      );
      await click("Cancel");
      await until("!document.querySelector('dialog.preferences')");
      const notice = await evaluate(
        "document.querySelector('[data-testid=origin-notice] .notice-text')?.innerText",
      );
      assert.equal(notice, "5 share an origin · 1 with possible changes");
      await clickTest("origin-notice");
      await until(
        "document.querySelectorAll('[data-testid=compare-copy]').length===5",
      );
      assert(
        await evaluate(
          "Array.from(document.querySelectorAll('[data-testid=compare-copy]')).every(b=>b.textContent.includes('Last write')&&b.textContent.includes('Last commit'))",
        ),
      );
      await evaluate(
        "document.querySelector('.comparison .attention').closest('button').click()",
      );
      await until(
        "document.querySelector('article code')?.innerText.endsWith('copy-3')",
      );
      await clickTest("review-cleanup");
      await click("Close");
      await until("!document.querySelector('dialog[open]')");
      await clickTest("archive-start");
      await until("!!document.querySelector('[data-testid=archive-apply]')");
      await clickTest("archive-close");
      await clickTest("notice-no-remote");
      await until(
        "document.querySelectorAll('[data-testid=compare-copy]').length===1 && document.querySelector('article code')?.innerText.endsWith('private-notes')",
      );
      assert(
        !readdirSync(env.PROJECTARIUM_HOME).some(
          (x) => x.startsWith("archive-") || x.startsWith("quarantine-"),
        ),
      );
      await clickTest("settings");
      await until("!!document.querySelector('[data-testid=months]')");
      assert.equal(
        await evaluate("document.querySelector('[data-testid=months]').value"),
        "6",
      );
      await filter("[data-testid=months]", "12");
      await filter("[data-testid=workers]", "2");
      await clickTest("save-settings");
      await until("!document.querySelector('dialog.preferences')");
      assert(!existsSync(join(env.PROJECTARIUM_HOME, "Archives")));
      console.log(
        "Background five-copy comparison, one uncommitted, no remote, dismissed cleanup and archive OK",
      );
      return;
    }
    if (process.argv.includes("--archive")) {
      await until(
        "document.querySelectorAll('.card').length===1 && !!document.querySelector('article code') && !document.querySelector('[role=status]')",
      );
      const press = async (test) => {
        const q =
          "document.querySelector('[data-testid=" + test + "]:not(:disabled)')";
        await until("!!" + q);
        await evaluate(q + ".click()");
      };
      await press("archive-start");
      await until("!!document.querySelector('[data-testid=archive-apply]')");
      assert(
        await evaluate(
          "!document.querySelector('[data-testid=archive-exclude]').checked",
        ),
      );
      await press("archive-exclude");
      await press("archive-apply");
      await until("!!document.querySelector('[data-testid=archive-receipt]')");
      assert.equal(
        readdirSync(join(env.PROJECTARIUM_HOME, "Archives")).filter((entry) =>
          entry.startsWith("archive-"),
        ).length,
        1,
      );
      await press("archive-close");
      mkdirSync(join(env.PROJECTARIUM_HOME, "packing-interrupted"));
      await press("archive-history");
      await until(
        "!!document.querySelector('[data-testid=archive-incomplete]')",
      );
      await press("archive-restore");
      await press("restore-confirm");
      await until(
        "!!document.querySelector('[data-testid=restore-result] code')",
      );
      const restored = await evaluate(
        "document.querySelector('[data-testid=restore-result] code').textContent",
      );
      assert(restored.startsWith(env.PROJECTARIUM_HOME));
      assert.equal(
        readFileSync(join(restored, ".env.local"), "utf8"),
        "protected",
      );
      assert.deepEqual(
        readFileSync(join(restored, ".git", "index")),
        readFileSync(join(repo, ".git", "index")),
      );
      assert(!existsSync(join(restored, "target/debug/.cargo-lock")));
      assert(existsSync(join(repo, "target/debug/.cargo-lock")));
      console.log(
        "Native archive omission, history, verification and confirmed restore OK",
      );
      return;
    }
    if (process.argv.includes("--actions")) {
      await until(
        "document.querySelectorAll('.card').length===1 && !!document.querySelector('article code') && !document.querySelector('[role=status]')",
      );
      assert.equal(
        await evaluate("document.querySelector('article code').textContent"),
        repo,
      );
      const button = (test) =>
        evaluate(
          "document.querySelector('[data-testid=" + test + "]').click()",
        );
      const ready = (test) =>
        until(
          "!!document.querySelector('[data-testid=" +
            test +
            "]:not(:disabled)')",
        );
      const action = async (mode, source) => {
        await ready("review-cleanup");
        await button("review-cleanup");
        await ready("preview-" + mode);
        await button("preview-" + mode);
        await ready("cleanup-options");
        await button("cleanup-options");
        await ready("cleanup-entry");
        assert(
          await evaluate(
            "document.querySelectorAll('[data-testid=cleanup-entry]').length===1 && !document.querySelector('[data-testid=cleanup-entry]').checked && document.querySelector('[data-testid=cleanup-review]').disabled",
          ),
        );
        await button("cleanup-entry");
        await ready("cleanup-review");
        await button("cleanup-review");
        await ready("cleanup-phrase");
        const review = await evaluate(
          "document.querySelector('dialog.cleanup').textContent",
        );
        assert(
          review.includes(repo) &&
            review.includes(env.PROJECTARIUM_HOME) &&
            review.includes(source.split("/").at(-1)),
        );
        const phrase = await evaluate(
          "document.querySelector('[data-testid=cleanup-phrase]').textContent",
        );
        await filter("[data-testid=cleanup-confirm]", "YES");
        assert(
          await evaluate(
            "document.querySelector('[data-testid=cleanup-apply]').disabled",
          ),
        );
        assert(existsSync(join(repo, source)));
        await filter("[data-testid=cleanup-confirm]", phrase);
        await ready("cleanup-apply");
        await button("cleanup-apply");
        await ready("cleanup-receipt");
        assert(
          (
            await evaluate(
              "document.querySelector('[data-testid=cleanup-receipt]').textContent",
            )
          ).includes("quarantined"),
        );
        assert(!existsSync(join(repo, source)));
        await button("cleanup-close");
        await until("!document.querySelector('dialog[open]')");
      };
      await action("artifacts", "target/debug/.cargo-lock");
      await new Promise((resolve) => setTimeout(resolve, 1000));
      await until("!document.querySelector('[role=status]')");
      await action("squeaky", "scratch.tmp");
      assert.equal(readFileSync(join(repo, ".env.local"), "utf8"), "protected");
      assert.equal(
        readFileSync(join(repo, "reference", "scratch.tmp"), "utf8"),
        "unique",
      );
      assert.equal(
        readFileSync(join(repo, "target/personal.txt"), "utf8"),
        "keep",
      );
      console.log(
        "PA-3.1 and PA-3.2 native unchecked selection, deliberate confirmation and receipt OK",
      );
      return;
    }
    await until(
      "document.querySelectorAll('.card').length===3 && !document.querySelector('[role=status]')",
    );
    const ids = await evaluate(
      "[...document.querySelectorAll('.card')].map(el=>el.dataset.checkout)",
    );
    assert.deepEqual(ids.sort(), rows.map((p) => p.candidate.id).sort());
    for (const title of ["Filters panel", "Details panel"]) {
      const panel = title === "Filters panel" ? "aside" : "article";
      const toggle =
        "document.querySelector('[aria-label=\"" + title + "\"]').click()";
      await evaluate(toggle);
      await until("!document.querySelector('" + panel + "')");
      await evaluate(toggle);
      await until("!!document.querySelector('" + panel + "')");
    }
    for (const size of ["L", "S", "M"]) {
      await click(size);
      await until("!!document.querySelector('.list.size" + size + "')");
    }
    await filter("input[type=search]", "lun");
    await until(
      "document.querySelector('.card strong')?.innerText==='Lunar & Co'",
    );
    await filter("input[type=search]", "nebula");
    await until(
      "document.querySelectorAll('.card').length===1 && document.querySelector('article h1')?.innerText==='Notebook'",
    );
    assert.equal(
      await evaluate(
        "document.querySelectorAll('article img,article script,article a').length",
      ),
      0,
    );
    await click("Reset");
    await filter("select", "MIT");
    await until("document.querySelectorAll('.card').length===2");
    await click("Reset");
    await until("document.querySelectorAll('.card').length===3");
    assert(await evaluate("!document.querySelector('input[type=date]')"));
    assert(
      await evaluate("!document.querySelector('[data-testid=assess-all]')"),
    );
    await until(
      "document.querySelector('[data-testid=coverage]').textContent.includes('3 of 3 checked')",
    );
    await evaluate("document.querySelector('[data-testid=older]').click()");
    await until(
      "document.querySelectorAll('.card').length===1 && document.querySelector('article h1')?.innerText==='Notebook'",
    );
    await evaluate("document.querySelector('[data-testid=older]').click()");
    await until("document.querySelectorAll('.card').length===3");
    await filter("[data-testid=activity-filter]", "quiet");
    await until(
      "document.querySelectorAll('.card').length===1 && document.querySelector('article h1')?.innerText==='Notebook'",
    );
    await filter("[data-testid=activity-filter]", "changes");
    await until(
      "Array.from(document.querySelectorAll('.card strong')).some(el=>el.innerText==='Lunar & Co')",
    );
    await click("Reset");
    await until("document.querySelectorAll('.card').length===3");
    await evaluate("document.querySelector('nav button').click()");
    await until("document.querySelectorAll('.card').length===1");
    const start = performance.now();
    await click("Refresh");
    await until("!!document.querySelector('[role=status]')");
    console.log(
      "Refresh to Cancel control (ms)",
      Math.round(performance.now() - start),
    );
    await filter("input[type=search]", "notindexed");
    await until(
      "document.querySelectorAll('.card').length===0 && !!document.querySelector('[role=status]')",
    );
    await click("Cancel");
    await click("Reset");
    await until(
      "document.querySelector('.location')?.innerText.includes('canceled')",
    );
    await click("Retry");
    await until(
      "document.querySelector('.location')?.innerText.includes('complete') && !document.querySelector('[role=status]')",
    );
    await click("All projects");
    await until("document.querySelectorAll('.card').length===3");
    await evaluate(
      "window.panel=document.querySelector('article');window.gridWidth=document.querySelector('.list').clientWidth",
    );
    for (const i of [1, 2, 0, 2, 1]) {
      await evaluate("document.querySelectorAll('.card')[" + i + "].click()");
      await until(
        "document.querySelector('article code')?.textContent===document.querySelectorAll('.card')[" +
          i +
          "].title && !document.querySelector('.pending-readme')",
      );
      assert(
        await evaluate(
          "window.panel===document.querySelector('article') && window.gridWidth===document.querySelector('.list').clientWidth",
        ),
      );
    }
    // Exercise real Tauri commands through the visible controls.
    await filter("input[type=search]", "unar");
    await until(
      "document.querySelector('article code')?.textContent.endsWith('Lunar & Co')",
    );
    const button = (test) =>
      evaluate("document.querySelector('[data-testid=" + test + "]').click()");
    await button("settings");
    await until("!!document.querySelector('[data-testid=months]')");
    await filter("[data-testid=months]", "3");
    await button("save-settings");

    await until("!!document.querySelector('[data-testid=activity-report]')");
    const evidence = await evaluate(
      "document.querySelector('[data-testid=activity-report]').textContent",
    );
    assert(
      evidence.includes("3 months") && evidence.includes(assessment.rating),
    );
    await filter("[data-testid=activity-filter]", assessment.rating);
    await until("document.querySelectorAll('.card').length===1");
    await button("review-cleanup");
    await until("!!document.querySelector('[data-testid=preview-artifacts]')");
    await button("preview-artifacts");
    await until(
      "!!document.querySelector('[data-testid=preview-report][open]')",
    );
    const report = () =>
      evaluate(
        "document.querySelector('[data-testid=preview-report]').textContent",
      );
    const artifacts = await report();
    assert(
      artifacts.includes("target") &&
        artifacts.includes("Tracked") &&
        !artifacts.includes("scratch.tmp"),
    );
    await button("close-report");
    await click("Reset");
    await until("document.querySelectorAll('.card').length===3");
    await evaluate(
      "[...document.querySelectorAll('input[data-include]')].forEach(x=>x.click())",
    );
    await button("batch-cleanup");
    await until("!!document.querySelector('[data-testid=preview-squeaky]')");
    await button("preview-squeaky");
    await until("document.querySelectorAll('.inspection').length===3");
    const squeaky = await report();
    for (const wanted of [
      "scratch.tmp",
      ".env.local",
      "reference/secret",
      "Reclaimable space is unknown",
      "blocked",
      "preserve",
    ])
      assert(squeaky.includes(wanted), wanted);
    assert.equal(
      await evaluate(
        "[...document.querySelectorAll('dialog[open] button')].some(b=>/^(delete|apply|clean now|execute|remove|archive)/i.test(b.innerText.trim()))",
      ),
      false,
    );
    await button("close-report");
    console.log(
      "M2 activity window/filter, artifact blocker, cross-root Squeaky preview and preserved data OK",
    );
    if (process.argv.includes("--native")) {
      const native = (...args) =>
        execFileSync(
          "powershell.exe",
          [
            "-NoProfile",
            "-File",
            "verification/native.ps1",
            "-AppPid",
            String(child.pid),
            ...args,
          ],
          { windowsHide: true, timeout: 15000 },
        );
      await filter("input[type=search]", "unar");
      await until(
        "document.querySelector('article code')?.textContent.endsWith('Lunar & Co')",
      );
      await click("Open folder");
      native("-Fixture", repo, "-Explorer");
      await click("Add root");

      native("-Fixture", hidden);
      await until(
        "document.querySelectorAll('nav button').length===3 && document.querySelector('.location')?.innerText.includes('complete')",
      );
      await until("document.querySelectorAll('.card').length===0");
      assert(run("roots").some((r) => r.root.path === hidden));
      const picked = run("roots").find((r) => r.root.path === hidden).root;
      assert(!picked.folders && !picked.nested);
      await button("root-options");
      await until("!!document.querySelector('[data-testid=root-save]')");
      await evaluate(
        "document.querySelector('dialog[open] input[type=checkbox]').click()",
      );
      await button("root-save");
      await until(
        "document.querySelector('.location')?.innerText.includes('Folder projects included') && !document.querySelector('[role=status]')",
      );
      assert(run("roots").find((r) => r.root.id === picked.id).root.folders);
      await click("Forget root");
      await until("!!document.querySelector('dialog[open]')");
      await evaluate("document.querySelector('dialog[open] .primary').click()");
      await until("document.querySelectorAll('nav button').length===2");
      console.log("Explorer, native picker and Forget root OK");
    }
    console.log(
      "WebView2 parity, search, inert preview, stable inspector, batch activity/license, root, cancel/retry, detail OK",
    );
  } finally {
    ws?.close();
    if (upgrade && child.pid && child.exitCode === null) {
      // Request a normal close so WebView2 can flush localStorage before the
      // next installer replaces the desktop executable.
      try {
        execFileSync(
          "powershell.exe",
          [
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-Process -Id " + child.pid + ").CloseMainWindow()",
          ],
          { windowsHide: true, timeout: 5000 },
        );
        await Promise.race([exited, delay(6000, undefined, { ref: false })]);
      } finally {
        if (child.exitCode === null) {
          child.kill();
          await exited;
        }
      }
    } else if (child.pid) child.kill();
    await delay(900);
  }
}
try {
  if (triage) {
    const now = Date.now();
    const ago = days => new Date(now - days * 86400000);
    for (const [root, name, origin, write, commit] of triageCases) {
      const path = join(root, name);
      doc(path, "# " + name + "\n");
      git(path, "init", "-q", "-b", "main");
      // Match the index timestamp to the backdated file on clean copies.
      utimesSync(join(path, "README.md"), ago(write), ago(write));
      git(path, "-c", "core.autocrlf=false", "add", "README.md");
      gitEnv.GIT_AUTHOR_DATE = gitEnv.GIT_COMMITTER_DATE = ago(commit).toISOString();
      git(path, "commit", "-qm", "Synthetic history");
      if (origin)
        git(path, "config", "remote.origin.url", "https://example.invalid/sample/" + origin + ".git");
      if (name === "Zephyr sandbox")
        writeFileSync(join(path, "pending.txt"), "uncommitted");
    }
    const before = digest();
    run("add", a);
    run("add", b);
    assert(run("scan").every(e => e.outcome === "complete"));
    const rows = run("search");
    assert.equal(rows.length, triageCases.length);
    await desktop(rows);
    assert.equal(digest(), before);
    console.log("Triage source tree SHA-256 unchanged");
  } else if (removal) {
    if (upgrade) install(baseline);
    gitEnv.GIT_ALLOW_PROTOCOL = "file";
    doc(b, "# Sample project\n");
    git(b, "init", "-q", "-b", "main");
    git(b, "-c", "core.autocrlf=false", "add", "README.md");
    git(b, "commit", "-qm", "first");
    for (const target of [repo, join(a, "Keeper")]) {
      git(
        a,
        "clone",
        "-q",
        "--no-hardlinks",
        "-c",
        "core.autocrlf=false",
        b,
        target,
      );
      git(
        target,
        "config",
        "remote.origin.url",
        "https://example.invalid/sample/same.git",
      );
    }
    const before = digest();
    const source = treeHash(repo);
    run("add", a);
    run("scan");
    const rows = run("search");
    assert.equal(rows.length, 2);
    await desktop(rows);
    if (upgrade) {
      const saved = durableState();
      assert.equal(saved.quarantine, source);
      const [receipt] = run("archives");
      assert.equal(receipt.sha256, saved.zip);
      assert.deepEqual(receipt.excluded, []);
      const catalogBeforeSetup = treeHash(env.PROJECTARIUM_HOME);
      let preserved;
      if (interrupted) {
        install(candidate, true);
        assert.equal(treeHash(env.PROJECTARIUM_HOME), catalogBeforeSetup);
        preserved = [installDir, treeHash(installDir)];
        assert.throws(() => install(candidate), (err) => err.status === 2);
        installDir = join(dir, "Recovered Installation");
        exe = join(installDir, "projectarium");
      }
      install(candidate);
      if (preserved) assert.equal(treeHash(preserved[0]), preserved[1]);
      assert.equal(treeHash(env.PROJECTARIUM_HOME), catalogBeforeSetup);
      assert.deepEqual(durableState(), saved);
      assert.equal(run("archives")[0].id, receipt.id);
      assert(run("verify-archive", receipt.id).sha256_matches);
      assert.equal(run("search").length, 1);
      await desktop(rows, undefined, true);
      const [updated] = run("archives");
      assert.equal(updated.id, receipt.id);
      assert.equal(updated.restored.length, 1);
      assert.equal(treeHash(updated.restored[0]), source);
      assert.equal(fileHash(updated.destination), saved.zip);
      console.log(
        (interrupted ? "Recovered interrupted upgrade " : "Installed ") + baseline + " → " + candidate + " persisted IDs, preferences, key, receipts and hashes; separate ZIP restore and original recovery OK",
      );
    }
    assert.equal(digest(), before);
    assert.deepEqual(
      run("search")
        .map((r) => r.candidate.id)
        .sort(),
      rows.map((r) => r.candidate.id).sort(),
    );
    console.log("Recovered IDs and complete tree hashes unchanged");
  } else if (process.argv.includes("--observations")) {
    for (let i = 0; i < 6; i++) {
      const path = join(i < 3 ? a : b, i === 5 ? "private-notes" : "copy-" + i);
      doc(path, "# Synthetic checkout\n");
      git(path, "init", "-q");
      git(path, "-c", "core.autocrlf=false", "add", "README.md");
      git(path, "commit", "-qm", "Initial");
      if (i < 5)
        git(
          path,
          "config",
          "remote.origin.url",
          ["https:", "", "example.invalid", "local", "same.git"].join("/"),
        );
      if (i === 3) writeFileSync(join(path, "pending.txt"), "uncommitted");
    }
    const before = digest();
    run("add", a);
    run("add", b);
    run("scan");
    const observations = run("observations");
    assert.equal(observations.length, 6);
    assert.equal(
      new Set(observations.filter((o) => o.git.origin).map((o) => o.git.origin))
        .size,
      1,
    );
    assert.equal(
      observations.filter((o) => o.git.remote === "no_remote").length,
      1,
    );
    assert(!JSON.stringify(observations).includes("example.invalid"));
    await desktop(run("search"));
    await desktop(run("search"), undefined, true);
    assert.equal(digest(), before);
  } else if (
    process.argv.includes("--actions") ||
    process.argv.includes("--archive")
  ) {
    git(repo, "init", "-q");
    writeFileSync(join(repo, "Cargo.toml"), "[workspace]\n");
    writeFileSync(
      join(repo, ".gitignore"),
      "target/\n*.tmp\n.env*\nreference/\n",
    );
    git(repo, "-c", "core.autocrlf=false", "add", "Cargo.toml", ".gitignore");
    git(repo, "commit", "-qm", "fixture");
    mkdirSync(join(repo, "target/debug"), { recursive: true });
    writeFileSync(join(repo, "target/debug/.cargo-lock"), "");
    writeFileSync(join(repo, "target/personal.txt"), "keep");
    writeFileSync(join(repo, "scratch.tmp"), "scratch");
    writeFileSync(join(repo, ".env.local"), "protected");
    if (!process.argv.includes("--archive")) {
      mkdirSync(join(repo, "reference"));
      git(join(repo, "reference"), "init", "-q");
      writeFileSync(join(repo, "reference", "scratch.tmp"), "unique");
    }
    mkdirSync(b, { recursive: true });
    const original = digest();
    run("add", a);
    run("scan");
    const rows = run("search");
    assert.equal(rows.length, 1);
    assert.equal(rows[0].candidate.path, repo);
    await desktop(rows);
    if (process.argv.includes("--archive")) assert.equal(original, digest());
  } else {
    doc(repo, "# Observatory\nTelescope");
    writeFileSync(join(repo, "LICENSE"), "SPDX-License-Identifier: MIT\n");
    writeFileSync(join(repo, ".gitignore"), "reference/\n*.tmp\n.env*\n");
    writeFileSync(join(repo, "Cargo.toml"), "[workspace]\n");
    mkdirSync(join(repo, "target"));
    writeFileSync(join(repo, "target", "tracked.txt"), "tracked");
    git(repo, "init", "-q");
    git(repo, "-c", "core.autocrlf=false", "add", ".");
    git(repo, "commit", "-qm", "fixture");
    mkdirSync(b);
    git(repo, "worktree", "add", "-q", "--detach", work);
    git(hidden, "init", "-q");
    writeFileSync(
      join(repo, ".gitignore"),
      "reference/\n*.tmp\n.env*\ntarget/\n",
    );
    writeFileSync(join(repo, "scratch.tmp"), "scratch");
    writeFileSync(join(repo, ".env.local"), "fixture");
    writeFileSync(join(repo, ".git", "info", "exclude"), "*.private\n");
    writeFileSync(join(repo, "only.private"), "private");
    // Keep real ignore queries in flight long enough to test concurrent search.
    if (process.argv.includes("--desktop")) {
      for (let n = 0; n < 20; n++)
        mkdirSync(join(repo, "section" + n, "source"), { recursive: true });
    }
    doc(
      notes,
      "# Notebook\nLunar nebula\n<script>throw 1</script>\n![image](https://invalid.invalid/image)",
    );
    utimesSync(join(notes, "README.md"), 946684800, 946684800);
    doc(join(b, "vendor", "noise"), "unwanted");
    const before = digest();
    run("add", a, "--nested");
    const second = run("add", b, "--folders");
    const extra = run("add", hidden, "--nested");
    const cold = run("scan");
    assert(cold.every((e) => e.outcome === "complete"));
    assert.equal(run("search", "--root", extra.id).length, 0);
    run("forget", extra.id);
    const rows = run("search");
    assert.equal(rows.length, 3);
    assert.equal(run("search", "unar")[0].candidate.path, repo);
    assert.equal(run("search", "lun")[0].candidate.path, repo);
    const note = run("search", "nebula")[0];
    assert.equal(run("detail", note.candidate.id).project.license, "absent");
    assert(run("scan").every((e) => !e.counters.readmes));
    assert.equal(before, digest());
    console.log(
      "CLI cold counters",
      cold.map((e) => e.counters),
    );
    const main = rows.find((r) => r.candidate.path === repo).candidate.id;
    const assessment = run("assess", main, "--months", "3");
    assert.equal(assessment.months, 3);
    assert.equal(assessment.rating, "review");
    assert.equal(assessment.ignored, true);
    assert.equal(run("assess", note.candidate.id).staged, null);
    const plan = run("preview", "squeaky", main, note.candidate.id, main);
    assert.equal(plan.projects.length, 2);
    assert.equal(plan.mode, "squeaky");
    assert(plan.expires > plan.checked && plan.operation_id.length === 64);
    const [primary, folder] = plan.projects;
    assert.equal(primary.index_stamp.length, 64);
    assert(folder.inspection.blockers.length > 0);
    const item = (p) => primary.inspection.items.find((i) => i.path === p);
    assert.equal(item("target")?.decision, "blocked");
    assert.equal(item("reference/secret")?.group, "reference");
    assert.equal(item("scratch.tmp")?.decision, "review");
    assert.equal(item(".env.local")?.decision, "preserve");
    assert.equal(item("only.private")?.decision, "preserve");
    assert(item("only.private").rule.includes("info/exclude"));
    const ordinary = run("preview", "artifacts", main);
    assert(
      !ordinary.projects[0].inspection.items.some(
        (i) => i.path === "scratch.tmp",
      ),
    );
    assert.equal(before, digest());
    console.log(
      "M2 CLI assessment, immutable batch, protection and unchanged SHA-256 OK",
    );
    if (process.argv.includes("--desktop")) await desktop(rows, assessment);
    assert.equal(before, digest());
    renameSync(b, b + " offline");
    assert.equal(run("scan", second.id)[0].outcome, "unavailable");
    assert(run("search", "nebula")[0].stale);
    renameSync(b + " offline", b);
    const moved = join(b, "Moved");
    renameSync(notes, moved);
    doc(moved, "# Updated\ncomet");
    doc(join(b, "Added"), "# New");
    const edited = digest();
    assert.equal(run("scan", second.id)[0].counters.readmes, 2);
    assert.equal(run("search").length, 4);
    assert.equal(run("search", "comet")[0].candidate.id, note.candidate.id);
    assert.equal(run("search", "nebula").length, 0);
    assert.equal(edited, digest());
    console.log(
      "CLI overlap, offline, edit, rename, add and unchanged SHA-256 OK",
    );
  }
} finally {
  rmSync(dir, { recursive: true, maxRetries: 10, retryDelay: 300 });
}
