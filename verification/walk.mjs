import { baselineHashes } from "./retained.mjs";
import { version as candidate } from "./version.mjs";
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
import { join, resolve, dirname } from "node:path";
import { tmpdir } from "node:os";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { setTimeout as delay } from "node:timers/promises";
import { createServer } from "node:net";
import {
  contextMenuWalk,
  logger,
  paneStabilityWalk,
  scheduleWalk,
  setupFixtures,
  spaceFilterWalk,
  updateNoticeWalk,
} from "./desktop-checks.mjs";
import { shelfWalk } from "./shelf-walk.mjs";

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
  // The --retry-root walk checks that a background rescan reaches an open
  // review; the app normally waits minutes between watcher rescans.
  ...(process.argv.includes("--retry-root")
    ? { PROJECTARIUM_RESCAN_GAP_MS: "0" }
    : {}),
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
const unique = process.argv.includes("--unique");
const emptyRoot = process.argv.includes("--empty-root");
const removal = unique || upgrade || process.argv.includes("--removal");
let installDir = join(dir, "Installed Projectarium");
let exe = upgrade
  ? join(installDir, "projectarium")
  : resolve(process.env.PA_FIXTURE_BIN || "target/debug", "projectarium");
function install(version, interrupt = false) {
  assert.equal(process.platform, "win32");
  const setup = resolve(
    interrupt
      ? "target/fault-fixtures/interrupt-publish.exe"
      : "target/packages/Projectarium-" + version + "-x64-setup.exe",
  );
  assert(existsSync(setup));
  if (retained && version === baseline) {
    assert.equal(
      fileHash(setup),
      baselineHashes.setup,
      "Expected the retained PA-5.2 installer, not a freshly rebuilt baseline",
    );
  }
  assert.equal(
    fileHash(setup),
    readFileSync(setup + ".sha256", "ascii")
      .trim()
      .split(/\s+/)[0],
  );
  assert(installDir.startsWith(dir + "\\") && !installDir.includes('"'));
  // NSIS requires a final unquoted /D, even with spaces. Only argv[0] is quoted.
  const launch = () =>
    execFileSync(setup, ["/S", "/NOSHORTCUT", "/D=" + installDir], {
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
    assert.equal(
      fileHash(exe + "-desktop.exe"),
      baselineHashes["projectarium-desktop.exe"],
    );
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
    zip: fileHash(
      join(bundle, readdirSync(bundle).find((n) => n.endsWith(".zip"))),
    ),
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
const keeperTest = process.argv.includes("--keepers");
const individual = process.argv.includes("--individual");
const design = join(a, "Mosaic & Ink 二");
const relink = process.argv.includes("--relink");
const cargoCleanup = process.argv.includes("--cargo-cleanup");
const pythonCleanup = process.argv.includes("--python-cleanup");
const historyCheck = process.argv.includes("--history");
const shelfCheck = process.argv.includes("--shelf");
const twins = [join(a, "Twin"), join(a, "Skip"), join(b, "Twin")];
const continuity = process.argv.includes("--continuity");
const retryRoot = process.argv.includes("--retry-root");
const outputSizes = process.argv.includes("--output-sizes");
// PA-8.10 desktop checks (verification/desktop-checks.mjs).
const pa810 = [
  ["--pane-stability", "pane"],
  ["--space-filter", "space"],
  ["--context-menu", "menu"],
  ["--schedule", "schedule"],
  ["--update-notice", "update"],
].find(([flag]) => process.argv.includes(flag))?.[1];
const reviewSpeed = process.argv.includes("--review-speed");
const alreadyAbsent = process.argv.includes("--already-absent");
const recommended = process.argv.includes("--recommended");
// The archive dialog defaults to Deep clean, ZIP, then delete the folder
// (PA-I72). Older walks check the ZIP-only archive: pick it explicitly.
const ZIP_ONLY =
  "(()=>{const n=document.querySelector('[data-testid=archive-clean-none]');const r=document.querySelector('[data-testid=archive-remove]');if(!n||!r)return !n&&!r&&!!document.querySelector('[data-testid=archive-files]');if(!n.checked)n.click();if(r.checked)r.click();return n.checked&&!r.checked&&!!document.querySelector('[data-testid=archive-files]')})()";
const dependencies =
  recommended ||
  pythonCleanup ||
  cargoCleanup ||
  process.argv.includes("--dependency-cleanup");
const dependencyFolder = cargoCleanup
  ? "target"
  : pythonCleanup
    ? ".venv"
    : "node_modules";
const dependencyFile = cargoCleanup
  ? "debug/deps/sample.d"
  : pythonCleanup
    ? "Scripts/python.exe"
    : "demo/index.js";
const relocated = join(b, "Renamed artwork λ");
const triage = process.argv.includes("--triage") || keeperTest;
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
  const longWalk =
    removal || retryRoot || historyCheck || process.argv.includes("--actions");
  const attempts = continuity ? 2400 : longWalk ? 1200 : 200;
  for (let i = 0; i < attempts; i++) {
    const result = await fn();
    if (result) return result;
    await delay(75);
  }
  throw Error("Timeout waiting for " + label);
}
async function captureFixture(command, evaluate, output, crop = false) {
  // Replace only the disposable path prefix during capture. Never save a
  // screenshot if a current profile or an unmasked fixture path is visible.
  try {
    assert(
      await evaluate(`(() => {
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
      })()`),
      "Fixture prefix remained visible",
    );
    const clip = crop
      ? await evaluate(
          "(()=>{const {x,y,width,height}=document.querySelector('dialog[open]').getBoundingClientRect();return {x,y,width,height,scale:1}})()",
        )
      : undefined;
    const image = await command("Page.captureScreenshot", {
      format: "png",
      clip,
    });
    writeFileSync(
      resolve("target", output + ".png"),
      Buffer.from(image.data, "base64"),
    );
  } finally {
    await evaluate(
      "window.masked.forEach(([node, original]) => node.data = original);delete window.masked",
    );
  }
}
async function triageWalk(rows, command, evaluate, until, filter) {
  const el = (id) => "document.querySelector('[data-testid=" + id + "]')";
  const press = async (id) => {
    await until(el(id) + "?.matches(':not(:disabled)')");
    await evaluate(el(id) + ".click()");
  };
  const ids = triageCases.map(
    ([root, name]) =>
      rows.find((r) => r.candidate.path === join(root, name)).candidate.id,
  );
  const groups = async (expected) => {
    const count = expected.flat().length;
    await until(
      "document.querySelectorAll('[data-testid=duplicate-copy]').length===" +
        count,
    );
    const shown =
      await evaluate(`Array.from(document.querySelectorAll('[data-testid=duplicate-group]'),
      g => Array.from(g.querySelectorAll('[data-testid=duplicate-copy]'), c => c.dataset.checkout))`);
    assert.deepEqual(
      shown.map((g) => [...g].sort()),
      expected.map((g) => g.map((i) => ids[i]).sort()),
    );
    assert(
      await evaluate(`Array.from(document.querySelectorAll('[data-testid=duplicate-copy]'))
      .every(c => c.innerText.includes('Last write') && c.innerText.includes('Last commit'))`),
    );
    return shown;
  };
  const layout = async (view, width) => {
    await command("Emulation.setDeviceMetricsOverride", {
      width,
      height: 800,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await until("innerWidth===" + width);
    await delay(200);
    assert(
      await evaluate("document.documentElement.scrollWidth<=innerWidth"),
      view + " overflow at " + width,
    );
    if (process.env.PA_TRIAGE_CAPTURE !== "1") return;
    await captureFixture(command, evaluate, "triage-" + view + "-" + width);
  };
  const all = async () => {
    await press("all-projects");
    await until("document.querySelectorAll('.card').length===" + ids.length);
    assert(!(await evaluate("!!" + el("selected-count"))));
  };
  await until(
    el("coverage") +
      "?.innerText.includes('" +
      ids.length +
      " of " +
      ids.length +
      " checked')",
  );
  await press("duplicates");
  const ordered = await groups([
    [0, 1, 2],
    [3, 4, 5, 6],
  ]);
  assert.equal(ordered[0][0], ids[0], "Changed copy should appear first");
  for (const width of [1220, 940]) await layout("duplicates", width);
  await press("older-only");
  await until(el("older-only") + "?.getAttribute('aria-pressed')==='true'");
  // Without the changed copy, the oldest Atlas copy now sorts first.
  await groups([[3], [1, 2]]);
  assert.deepEqual(
    await evaluate(`Array.from(document.querySelectorAll('[data-testid=duplicate-group]'),
    g => g.querySelector('strong').innerText)`),
    ["1 of 4 checkouts", "2 of 3 checkouts"],
  );
  await evaluate(
    "document.querySelectorAll('[data-testid=group-select]')[1].click()",
  );
  await until(el("selected-count") + "?.textContent.trim()==='2 selected'");
  // The first row belongs to the other group. Opening its menu must not
  // change which two copies are about to be reviewed.
  await evaluate(
    el("duplicate-copy") +
      ".dispatchEvent(new KeyboardEvent('keydown',{key:'ContextMenu',bubbles:true}))",
  );
  await until(el("copy-folder-path") + "===document.activeElement");
  assert.equal(
    await evaluate("document.querySelector('.folder-menu-path').title"),
    join(...triageCases[3].slice(0, 2)),
  );
  await evaluate(
    el("copy-folder-path") +
      ".dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))",
  );
  await until("!" + el("folder-menu"));
  await press("batch-cleanup");
  await until(
    "document.querySelectorAll('[data-testid=preview-report] .inspection').length===2",
  );
  const report = await evaluate(el("preview-report") + ".textContent");
  triageCases.forEach(([root, name], i) =>
    assert.equal(report.includes(join(root, name)), i === 1 || i === 2, name),
  );
  await press("close-report");
  await until("!document.querySelector('dialog[open]')");
  await press("batch-archive");
  await until(
    "document.querySelectorAll('[data-testid=batch-item]').length===2",
  );
  await press("archive-close");
  await until("!document.querySelector('[data-testid=archive-batch]')");
  assert(!existsSync(join(env.PROJECTARIUM_HOME, "Archives")));
  await press("older-only");
  await until("!document.querySelector('[data-testid=selected-count]')");
  await filter("input[type=search]", "Atlas");
  await groups([[3, 4, 5, 6]]);
  await press("select-all");
  await until(el("selected-count") + "?.textContent.trim()==='4 selected'");
  await filter("input[type=search]", "Atlas prototype");
  await until("!!document.querySelector('.library-empty')");
  assert(!(await evaluate("!!" + el("selected-count"))));
  assert(await evaluate(el("select-all") + ".disabled"));
  await all();
  await press("duplicates");
  await evaluate(
    "[...document.querySelectorAll('nav button')].find(b=>b.title===" +
      JSON.stringify(a) +
      ").click()",
  );
  await groups([
    [0, 2],
    [4, 5],
  ]);
  await press("group-select");
  await until(el("selected-count") + "?.textContent.trim()==='2 selected'");
  await press("group-select");
  await until("!" + el("selected-count"));
  await all();
  await press("compare-badge");
  await until(
    "document.querySelectorAll('[data-testid=compare-copy]').length>=3",
  );
  await all();
  await press("older");
  await until("document.querySelectorAll('.card').length===4");
  assert.deepEqual(
    await evaluate(
      "Array.from(document.querySelectorAll('.card'), c => c.dataset.checkout)",
    ),
    [3, 1, 2, 7].map((i) => ids[i]),
    "Sort oldest first by latest write or commit",
  );
  for (const width of [1220, 940]) await layout("older", width);
  await press("older-compare");
  await until(
    "document.querySelectorAll('[data-testid=compare-copy]').length===4",
  );
  await all();
  console.log(
    "Native triage at 1220 and 940: dirty group first, older copies only, scoped cleanup preview, oldest-first cards and reset OK",
  );
}
async function keeperWalk(rows, evaluate, until, reopened) {
  const el = (id) => "document.querySelector('[data-testid=" + id + "]')";
  async function press(id) {
    await until(el(id) + "?.matches(':not(:disabled)')");
    await evaluate(el(id) + ".click()");
  }
  await until(
    el("coverage") +
      "?.innerText.includes('" +
      rows.length +
      " of " +
      rows.length +
      " checked')",
  );
  await press("older");
  for (const [name, source] of [
    ["Early draft", "Write"],
    ["Empty scaffold", "Folder estimate"],
  ]) {
    await until(
      "Array.from(document.querySelectorAll('.age-row')).some(r=>r.innerText.includes('" +
        name +
        "') && r.innerText.includes('" +
        source +
        "'))",
    );
  }
  await press("duplicates");
  const copy = (name) =>
    "document.querySelector('[data-checkout=\"" +
    rows.find((r) => r.candidate.path.endsWith(name)).candidate.id +
    "\"]')";
  const star = (name) =>
    copy(name) +
    "?.closest('.duplicate-row')?.querySelector('[data-testid=keeper-toggle]')";
  const saved = (name, value) =>
    until(star(name) + "?.getAttribute('aria-pressed')==='" + value + "'");
  const choose = async (name, value) => {
    await evaluate(star(name) + ".click()");
    await press("keeper-confirm");
    await saved(name, value);
  };
  const stable = "Zephyr stable",
    original = "Zephyr original";
  await saved(stable, reopened);
  if (!reopened) {
    await choose(stable, true);
    await press("group-select");
    await until(el("selected-count") + "?.textContent.trim()==='2 selected'");
    assert.equal(
      await evaluate(
        copy(stable) +
          ".closest('.duplicate-row').querySelector('input').checked",
      ),
      false,
    );
    await evaluate(copy(stable) + ".click()");
    await until(
      "!!document.querySelector('article [data-testid=keeper-toggle][aria-pressed=true]')",
    );
    assert(!(await evaluate("!!" + el("removal-start"))));
  } else {
    await choose(original, true);
    await saved(stable, false);
    await choose(original, false);
    console.log(
      "Native keeper, bulk exclusion, restart, change, clear and pre-first-commit ages OK",
    );
  }
}
async function folderMenuWalk(command, evaluate, until, native) {
  const project = "document.querySelector('.card[data-checkout]')";
  const rootId = run("roots").find((r) => r.root.path === a).root.id;
  const location = `document.querySelector('[data-location="${rootId}"]')`;
  const el = (id) => "document.querySelector('[data-testid=" + id + "]')";
  const menu = "document.querySelector('[role=menu][data-testid=folder-menu]')";
  const item = (id) =>
    menu + "?.querySelector('[role=menuitem][data-testid=" + id + "]')";
  const copy = item("copy-folder-path");
  const open = item("open-in-explorer");
  const key = async (name, code, modifiers = 0) => {
    for (const type of ["rawKeyDown", "keyUp"])
      await command("Input.dispatchKeyEvent", {
        type,
        key: name,
        code: name,
        windowsVirtualKeyCode: code,
        modifiers,
      });
  };
  const rightClick = async (element) => {
    const point = await evaluate(`(() => {
      const anchor = ${element};
      anchor.scrollIntoView({block: "nearest"});
      const r = anchor.getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
    })()`);
    for (const type of ["mousePressed", "mouseReleased"])
      await command("Input.dispatchMouseEvent", {
        type,
        ...point,
        button: "right",
        clickCount: 1,
      });
    await until(copy + " === document.activeElement");
  };
  // Never grant clipboard permissions or access the host clipboard.
  // This override lives only in the disposable application WebView.
  assert(
    await evaluate(`(() => {
    window.fixtureCopies = [];
    const clipboard = { writeText: async path => { window.fixtureCopies.push(path); } };
    Object.defineProperty(navigator, "clipboard", { value: clipboard });
    return navigator.clipboard === clipboard;
  })()`),
  );
  await until("document.querySelectorAll('.card[data-checkout]').length===1");
  await rightClick(project);
  await key("ArrowDown", 40);
  await until(open + " === document.activeElement");
  await key("ArrowUp", 38);
  await until(copy + " === document.activeElement");
  await evaluate(copy + ".click()");
  await until("!" + menu + " && window.fixtureCopies.length===1");
  assert.deepEqual(await evaluate("window.fixtureCopies"), [repo]);
  await until(project + " === document.activeElement");
  await key("F10", 121, 8);
  await until(copy + " === document.activeElement");
  await key("Escape", 27);
  await until("!" + menu + " && " + project + " === document.activeElement");
  await rightClick(location);
  await evaluate(copy + ".click()");
  await until("!" + menu + " && window.fixtureCopies.length===2");
  assert.deepEqual(await evaluate("window.fixtureCopies"), [repo, a]);
  await rightClick(project);
  await evaluate(open + ".click()");
  native("-Fixture", repo, "-Explorer");
  await until("!" + menu);
  await rightClick(location);
  assert.equal(await evaluate(open + ".innerText.trim()"), "Open in Explorer");
  await evaluate(open + ".click()");
  native("-Fixture", a, "-Explorer");
  await until("!" + menu);
  // Projects offer Clean and Deep clean; locations do not. Opening the
  // review only inspects; nothing is cleaned here.
  await rightClick(location);
  assert(!(await evaluate("!!" + item("clean-folder"))));
  await key("Escape", 27);
  await until("!" + menu);
  // Right-click a project other than the selected one: the review and the
  // details pane both name the project that was right-clicked.
  const selectedBefore = await evaluate(
    "document.querySelector('article[data-folder-id]')?.dataset.folderId",
  );
  await evaluate(el("all-projects") + ".click()");
  await until("document.querySelectorAll('.card[data-checkout]').length>1");
  const other =
    "[...document.querySelectorAll('.card[data-checkout]')].find(c=>c.dataset.checkout!==document.querySelector('article[data-folder-id]')?.dataset.folderId)";
  const otherName = await evaluate(
    other + "?.querySelector('strong')?.innerText",
  );
  assert(
    otherName,
    await evaluate(
      "JSON.stringify([...document.querySelectorAll('.card[data-checkout]')].map(c=>[c.dataset.checkout,c.innerText.slice(0,40)]).concat([[document.querySelector('article[data-folder-id]')?.dataset.folderId]]))",
    ),
  );
  for (const [test, scope] of [
    ["clean-folder", "artifacts"],
    ["deep-clean-folder", "squeaky"],
  ]) {
    const target = test === "clean-folder" ? other : project;
    const wanted = await evaluate(
      target + ".querySelector('strong').innerText",
    );
    const wantedId = await evaluate(target + ".dataset.checkout");
    await rightClick(target);
    await until(item(test) + "?.matches(':enabled')");
    await evaluate(item(test) + ".click()");
    await until(
      "!" +
        menu +
        " && " +
        el("preview-report") +
        "?.dataset.mode==='" +
        scope +
        "' && !" +
        el("cleanup-receipt"),
    );
    const shown = await evaluate(
      "[document.querySelector('dialog[open] h2')?.innerText, document.querySelector('article[data-folder-id] h1')?.innerText]",
    );
    assert.equal(
      await evaluate(
        "document.querySelector('article[data-folder-id]').dataset.folderId",
      ),
      wantedId,
    );
    assert(shown[0]?.includes(wanted), JSON.stringify([wanted, shown]));
    assert.equal(shown[1], wanted, JSON.stringify([wanted, shown]));
    await evaluate(el("close-report") + ".click()");
    await until("!document.querySelector('dialog[open]')");
  }
  // Leave the view as the rest of the walk expects it.
  await evaluate(
    `document.querySelector('.card[data-checkout="${selectedBefore}"]')?.click()`,
  );
  await until(
    `document.querySelector('article[data-folder-id]')?.dataset.folderId==="${selectedBefore}"`,
  );
  assert(existsSync(repo));
  console.log(
    "Project and root paths copied to mock, keyboard focus, native Explorer, and Clean and Deep clean from the menu OK",
  );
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
        ws.onclose = () => no(Error("WebView closed during " + method));
        ws.onmessage = (e) => {
          const msg = JSON.parse(e.data);
          if (msg.id !== seq) return;
          if (msg.error || msg.result.exceptionDetails)
            return no(
              Error(
                "Failed " +
                  method +
                  ": " +
                  (params.expression ?? msg.error?.message),
              ),
            );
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
      (await command("Runtime.evaluate", { expression, returnByValue: true }))
        .result.value;
    const until = (expr) => wait(() => evaluate(expr), expr);
    // R6.36: a confirmed cleanup runs in the background and the review
    // closes at once. Wait for the newest job to finish, then open its
    // receipt in the corner notice.
    const finishCleanup = async () => {
      await until("!document.querySelector('[data-testid=preview-report]')");
      const newest =
        "[...document.querySelectorAll('[data-testid=cleanup-job]')].pop()";
      await until(
        "['done','failed'].includes(" + newest + "?.dataset.state) && !!" +
          newest + ".querySelector('[data-testid=cleanup-job-details]')",
      );
      await evaluate(
        newest + ".querySelector('[data-testid=cleanup-job-details]').click()",
      );
      await until("!!document.querySelector('[data-testid=cleanup-receipt]')");
    };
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
    const checkSpace = async (deleted = false) => {
      await until("!!document.querySelector('[data-testid=space-receipt]')");
      const report = await evaluate(
        "document.querySelector('[data-testid=space-receipt]').textContent",
      );
      if (deleted) {
        assert.match(report, /bytes deleted/);
        assert.doesNotMatch(report, /No space reclaimed|quarantine/);
        const delta = await evaluate(
          "document.querySelector('[data-testid=reclaimed]').innerText",
        );
        assert.match(delta, /Estimated space reclaimed: [0-9]/);
        assert.match(delta, /Free space on [A-Z]: [+-]?[0-9]/);
        console.log(delta);
      } else assert.match(report, /No space reclaimed/);
      assert.doesNotMatch(report, /Unavailable/);
    };
    if (pa810) {
      const context = {
        command,
        evaluate,
        until,
        run,
        env,
        dir,
        a,
        b,
        child,
        log: logger(process.env.PA_WALK_LOG),
      };
      const walks = {
        pane: paneStabilityWalk,
        space: spaceFilterWalk,
        menu: contextMenuWalk,
        schedule: scheduleWalk,
        update: updateNoticeWalk,
      };
      await walks[pa810](context);
      return;
    }
    if (historyCheck || continuity || retryRoot) {
      const el = (id) => "document.querySelector('[data-testid=" + id + "]')";
      const press = async (id) => {
        await until(el(id) + "?.matches(':not(:disabled)')");
        await evaluate(el(id) + ".click()");
      };
      const coverage = (n) =>
        until(
          el("coverage") +
            "?.textContent.includes('" +
            n +
            " of " +
            n +
            " checked') && !document.querySelector('[role=status]')",
        );
      if (historyCheck) {
        const home = env.PROJECTARIUM_HOME;
        const storage = join(home, "Archives");
        const count = (id, n) =>
          until(
            "document.querySelectorAll('[data-testid=" +
              id +
              "]').length===" +
              n,
          );
        const bundles = () =>
          readdirSync(storage)
            .filter((n) => n.startsWith("archive-"))
            .map((n) =>
              JSON.parse(
                readFileSync(join(storage, n, "receipt.json"), "utf8"),
              ),
            );
        const verifyExplorer = async (path) => {
          assert(path.startsWith(home + "\\"));
          await delay(450);
          const error = await evaluate(
            "document.querySelector('dialog[open] [role=alert]')?.innerText",
          );
          if (error) throw Error(error);
          execFileSync(
            "powershell.exe",
            [
              "-NoProfile",
              "-File",
              "verification/native.ps1",
              "-AppPid",
              String(child.pid),
              "-Fixture",
              path,
              "-Explorer",
            ],
            { windowsHide: true, timeout: 15000 },
          );
        };
        await until(
          "document.querySelectorAll('.card').length===3 && !document.querySelector('[role=status]')",
        );
        if (reopened) {
          const started = Date.now();
          await press("archive-history");
          await count("archive-receipt", 2);
          const search = (value) =>
            filter("[data-testid=history-search]", value);
          await search("tWiN");
          await count("archive-receipt", 2);
          for (const r of bundles()) {
            const text = await evaluate(
              "[...document.querySelectorAll('[data-testid=archive-receipt]')].find(x=>x.textContent.includes(" +
                JSON.stringify(r.source) +
                "))?.innerText",
            );
            assert(text?.includes(r.destination));
            assert(
              text.includes(
                await evaluate(
                  "new Date(" + r.finished + "*1000).toLocaleString()",
                ),
              ),
            );
          }
          await search(b);
          await count("archive-receipt", 1);
          await press("open-archive");
          const selected = dirname(
            bundles().find((r) => r.source === twins[2]).destination,
          );
          await verifyExplorer(selected);
          assert(!readdirSync(selected).some((n) => n.startsWith("restore")));
          await press("archive-close");
          const cleanupStart = Date.now();
          await press("cleanup-history");
          // PA-8.1: Clean deletes build output permanently and records it.
          await count("cleanup-deletion", 1);
          await search("Skip");
          await count("cleanup-deletion", 0);
          await search("TWIN");
          await count("cleanup-deletion", 1);
          const op = readdirSync(home).find((n) => n.startsWith("cleanup-"));
          const deleted = JSON.parse(
            readFileSync(join(home, op, "receipt.jsonl"), "utf8")
              .trim()
              .split("\n")
              .at(-1),
          ).items[0].entry;
          assert.equal(deleted.source, join(twins[0], "target"));
          const text = await evaluate(el("cleanup-deletion") + ".innerText");
          assert(
            text.includes(deleted.source) && /Deleted permanently/.test(text),
          );
          assert(!(await evaluate("!!" + el("open-cleanup"))));
          console.log(
            "Restarted history checks (ms)",
            cleanupStart - started,
            Date.now() - cleanupStart,
          );
          await press("cleanup-history-close");
          return;
        }
        await coverage(3);
        const ids = twins.map(
          (p) => rows.find((r) => r.candidate.path === p).candidate.id,
        );
        for (const id of ids) {
          const input =
            "document.querySelector('input[data-include=" +
            JSON.stringify(id) +
            "]')";
          await until(input + "?.matches(':enabled')");
          await evaluate(input + ".click()");
          await until(input + ".checked");
        }
        // PA-I72: one dialog, projects on the left, each one's choices on
        // the right, archived one after another.
        await press("batch-archive");
        const item = (n) =>
          "document.querySelectorAll('[data-testid=batch-item]')[" + n + "]";
        await until(
          "[...document.querySelectorAll('[data-testid=batch-item]')].length===3 && [...document.querySelectorAll('[data-testid=batch-item]')].every(x=>x.dataset.state==='ready')",
        );
        // First: an exact copy kept beside the project. Second: skipped.
        await evaluate(item(0) + ".querySelector('button').click()");
        await until(
          "(()=>{const n=document.querySelector('[data-testid=archive-clean-none]');const r=document.querySelector('[data-testid=archive-remove]');if(!n||!r)return false;if(!n.checked)n.click();if(r.checked)r.click();return n.checked&&!r.checked})()",
        );
        await evaluate(item(1) + ".querySelector('[data-testid=batch-include]').click()");
        // Third: Clean, folder kept; it fails once because the folder is gone.
        await evaluate(item(2) + ".querySelector('button').click()");
        await until(
          "(()=>{const c=document.querySelector('[data-testid=archive-clean-artifacts]');const r=document.querySelector('[data-testid=archive-remove]');if(!c||!r)return false;if(!c.checked)c.click();if(r.checked)r.click();return c.checked&&!r.checked})()",
        );
        const moved = join(dir, "moved-away");
        renameSync(twins[2], moved);
        await press("batch-archive-start");
        await until(item(2) + ".dataset.state==='failed'");
        assert.equal(await evaluate(item(0) + ".dataset.state"), "done");
        assert.match(
          await evaluate(item(1) + ".innerText"),
          /Skipped/,
        );
        renameSync(moved, twins[2]);
        await evaluate(item(2) + ".querySelector('button').click()");
        await press("batch-retry");
        await until(item(2) + ".dataset.state==='ready'");
        const start = Date.now();
        await press("batch-archive-start");
        await until(item(2) + ".dataset.state==='done'");
        assert(existsSync(twins[2]));
        const sources = bundles().map((r) => r.source).sort();
        assert.deepEqual(sources, [twins[0], twins[2]].sort());
        const first = bundles().find((r) => r.source === twins[0]).destination;
        assert.equal(dirname(dirname(first)), storage);
        const hash = fileHash(first);
        console.log("Batch archive, failure and retry (ms)", Date.now() - start);
        assert.equal(fileHash(first), hash);
        await press("archive-close");
        await until("!document.querySelector('[data-testid=archive-batch]')");
        await evaluate(
          "document.querySelector('.card[data-checkout=" +
            JSON.stringify(ids[0]) +
            "]').click()",
        );
        await until(
          "document.querySelector('article code')?.textContent===" +
            JSON.stringify(twins[0]),
        );
        await press("review-cleanup");
        await count("cleanup-evidence", 1);
        assert(!(await evaluate("!!" + el("keep-output-copy"))));
        await until(el("cleanup-apply") + ".innerText.startsWith('Clean ')");
        await press("cleanup-apply");
        await finishCleanup();
        await count("cleanup-receipt", 1);
        await press("cleanup-close");
        assert(!existsSync(join(twins[0], "target")));
        for (const path of twins.slice(1))
          assert(existsSync(join(path, "target/debug/.cargo-lock")));
        return;
      }
      if (retryRoot) {
        await until(
          "!!" +
            el("retry-location") +
            " && !document.querySelector('[role=status]')",
        );
        await press("older");
        await until("document.querySelectorAll('.age-row').length===2");
        await press("select-all");
        const generations = () =>
          run("roots")
            .filter((s) => s.root.path !== b)
            .map((s) => s.generation);
        const before = generations();
        renameSync(join(dir, "offline"), b);
        await press("retry-location");
        await until(
          "!" +
            el("retry-location") +
            " && document.querySelectorAll('.age-row').length===3",
        );
        await delay(1200);
        assert.deepEqual(generations(), before);
        assert.equal(
          await evaluate(el("selected-count") + ".innerText"),
          "2 selected",
        );
        assert.equal(await evaluate(el("activity-filter") + ".value"), "older");
        console.log(
          "Retry restored one root without changing either other generation or selecting the returning project",
        );
        await press("batch-cleanup");
        await until(el("cleanup-apply") + "?.matches(':not(:disabled)')");
        mkdirSync(join(b, "unselected change"));
        await until(
          el("cleanup-apply") + "?.disabled && !!" + el("recheck-output"),
        );
        await press("close-report");
        await coverage(3);
        assert.equal(
          await evaluate(el("selected-count") + ".innerText"),
          "2 selected",
        );
        assert(
          rows.every((r) =>
            existsSync(join(r.candidate.path, "target/debug/.cargo-lock")),
          ),
        );
        console.log(
          "Background refresh invalidated the open approval but preserved both project choices",
        );
        return;
      }
      await coverage(35);
      await filter("input[type=search]", "Batch");
      await press("older");
      await until("document.querySelectorAll('.age-row').length===35");
      await press("select-all");
      const count = (n) =>
        until(
          el("selected-count") + "?.textContent.trim()==='" + n + " selected'",
        );
      await count(35);
      const reading = "document.querySelectorAll('.age-row .card')[21]";
      const focus = await evaluate(
        "(()=>{const r=" +
          reading +
          ";r.click();r.scrollIntoView({block:'center'});return r.title})()",
      );
      await delay(300);
      const inspected =
        "document.querySelector('article code')?.textContent===" +
        JSON.stringify(focus);
      await until(inspected);
      const position = () =>
        evaluate(
          "(()=>{const row=[...document.querySelectorAll('.age-row .card')].find(r=>r.title===" +
            JSON.stringify(focus) +
            "); const b=row.getBoundingClientRect(),p=row.closest('.age-list').getBoundingClientRect();return [b.top-p.top,p.bottom-b.bottom]})()",
        );
      console.log("Initial viewport margins", await position());
      const start = performance.now();
      for (const i of [0, 1])
        renameSync(join(a, "Batch " + i), join(dir, "away" + i));
      renameSync(join(dir, "extra"), join(a, "Batch new"));
      await coverage(34);
      await count(33);
      assert.match(
        await evaluate(el("selection-change") + ".innerText"),
        /^2 selections/,
      );
      assert(await evaluate(inspected));
      const margins = await position();
      console.log("Reconciled viewport margins", margins);
      assert(margins.every((n) => n >= 0));
      assert(
        await evaluate(
          "[...document.querySelectorAll('.age-row')].every(r=>r.querySelector('input').checked!==r.innerText.includes('Batch new'))",
        ),
      );
      assert.equal(
        await evaluate("document.querySelector('input[type=search]').value"),
        "Batch",
      );
      console.log(
        "Background 35 to 33 selections, reading position and search retained (ms)",
        Math.round(performance.now() - start),
      );
      renameSync(join(a, "Batch new"), join(dir, "extra"));
      for (const i of [0, 1])
        renameSync(join(dir, "away" + i), join(a, "Batch " + i));
      await coverage(35);
      await count(33);
      await press("select-all");
      await count(35);
      const started = performance.now();
      await press("batch-cleanup");
      const entries = (n) =>
        until(
          "document.querySelectorAll('[data-testid=cleanup-entry]:checked').length===" +
            n,
        );
      // PA-8.1: one review for the whole selection, no group selector.
      await entries(35);
      assert(
        !(await evaluate(
          "!!document.querySelector('select[aria-label=\"Cleanup review group\"]')",
        )),
      );
      assert(!(await evaluate("!!" + el("cleanup-phrase"))));
      const label = await evaluate(el("cleanup-apply") + ".innerText");
      assert.match(label, /^Clean 35 projects · /);
      console.log("35 fresh choices in one review, preparation (ms)", Math.round(performance.now() - started));
      await press("cleanup-apply");
      await finishCleanup();
      assert.match(
        await evaluate(el("cleanup-summary") + ".innerText"),
        /^Cleaned 35 projects · .* reclaimed$/,
      );
      assert(!(await evaluate("!!" + el("continue-cleanup"))));
      assert(rows.every((r) => !existsSync(join(r.candidate.path, "target"))));
      assert(!(await evaluate("!!" + el("selected-count"))));
      console.log(
        "35 selected once, one review, one confirmation, selection cleared (ms)",
        Math.round(performance.now() - started),
      );
      return;
    }
    if (outputSizes) {
      const el = (id) => "document.querySelector('[data-testid=" + id + "]')";
      const press = async (id) => {
        await until(el(id) + "?.matches(':not(:disabled)')");
        await evaluate(el(id) + ".click()");
      };
      const start = performance.now();
      const geometry = `Array.from(document.querySelectorAll('.list .card'), c => {
        const { x, y, width, height } = c.getBoundingClientRect();
        return [c.dataset.checkout, x, y, width, height, c.querySelector("strong").getBoundingClientRect().y];
      })`;
      await until("document.querySelectorAll('.list .card').length===4");
      const first = await evaluate(geometry);
      await until(el("coverage") + "?.textContent.includes('4 of 4 checked')");
      await until("document.querySelectorAll('.list .output-size').length===3");
      console.log(
        "Sizes shown without a click (ms)",
        Math.round(performance.now() - start),
      );
      assert.deepEqual(await evaluate(geometry), first, "Tiles moved during startup");
      // Explicitly remeasure a nonzero reading. It stays visible while the
      // new result is pending and geometry is independent of either value.
      await evaluate("document.querySelector('.list .output-size').closest('.card').click()");
      await until("document.querySelector('article code')?.textContent === document.querySelector('.list .card[aria-pressed=true]').title");
      await press("reindex-project");
      await until("!!document.querySelector('.list .output-size[data-saved=true]')");
      assert.deepEqual(await evaluate(geometry), first, "Tiles moved on saved size");
      await until("document.querySelectorAll('.list .output-size[data-saved=false]').length===3");
      assert.deepEqual(await evaluate(geometry), first, "Tiles moved on recheck");
      console.log("Stable startup grid and saved size during reindex OK");
      await press("older");
      await until("document.querySelectorAll('.age-row').length===3");
      // Sizes arrive by themselves; no button to measure them.
      assert(!(await evaluate("!!" + el("measure-output"))));
      await until(
        "document.querySelectorAll('.age-row .output-size').length===2 && !" +
          el("sizing"),
      );
      await press("sort-size");
      await until(el("sort-size") + ".getAttribute('aria-pressed')==='true'");
      const order = await evaluate(
        "Array.from(document.querySelectorAll('.age-row .card'), c=>[c.querySelector('strong').innerText,c.querySelector('.output-size')?.innerText ?? ''])",
      );
      assert.deepEqual(order, [
        ["Big", "Output · 4 MB"],
        ["Small", "Output · 800 KB"],
        ["Uncertain", ""],
      ]);
      await press("sort-size");
      assert(
        !(await evaluate("!!document.querySelector('.age-row input:checked')")),
      );
      await evaluate("document.querySelector('.age-row .card').click()");
      await until(
        "document.querySelector('article code')?.textContent.endsWith('Big')",
      );
      await press("review-cleanup");
      await until("!!" + el("open-tracked"));
      const summary = await evaluate(el("preview-report") + ".innerText");
      assert.match(summary, /target.*main.rs/i);
      assert(!(await evaluate("!!" + el("cleanup-apply"))));
      await press("open-tracked");
      await delay(400);
      const problem = await evaluate(
        "document.querySelector('dialog[open] [role=alert]')?.innerText",
      );
      if (problem) throw Error(problem);
      execFileSync(
        "powershell.exe",
        [
          "-NoProfile",
          "-File",
          "verification/native.ps1",
          "-AppPid",
          String(child.pid),
          "-Fixture",
          join(a, "Big", "target", "debug"),
          "-Explorer",
        ],
        { windowsHide: true, timeout: 15000 },
      );
      await press("close-report");
      await press("archive-start");
      await until("!!" + el("archive-apply"));
      const archive = await evaluate(
        "document.querySelector('dialog[open]').innerText",
      );
      assert.match(archive, /ZIP needs extra space/);
      assert(archive.includes(env.PROJECTARIUM_HOME));
      await press("archive-close");
      await press("all-projects");
      await until("document.querySelectorAll('.card').length===4");
      // Indexing progress lives in the left pane: one ring, one percentage.
      await until(
        "document.querySelector('aside [data-testid=indexing] svg.ring')?.getAttribute('aria-label')==='100% indexed'",
      );
      assert.equal(
        await evaluate(
          "document.querySelector('[data-testid=indexing-stage]')?.innerText",
        ),
        "Up to date",
      );
      // Indexing details are read only and list the last pass.
      await evaluate(el("indexing-details") + "?.setAttribute('open','')");
      if (process.env.PA_CAPTURE)
        await captureFixture(command, evaluate, "indexing-ring");
      assert.match(
        await evaluate(el("indexing-last") + "?.innerText"),
        /projects/,
      );
      return;
    }
    if (relink || dependencies) {
      const el = (id) => "document.querySelector('[data-testid=" + id + "]')";
      // Reconciliation can re-render the location between two WebView calls.
      const press = (id) =>
        until(
          "(()=>{const button=" +
            el(id) +
            ";if(!button || button.disabled)return false;button.click();return true})()",
        );
      if (relink) {
        await until("!!document.querySelector('nav [data-single=true]')");
        if (!reopened) {
          await evaluate(
            "document.querySelector('nav [data-single=true]').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}))",
          );
          await until(el("copy-folder-path") + "===document.activeElement");
          assert(await evaluate(el("open-in-explorer") + ".disabled"));
          assert.equal(
            await evaluate("document.querySelector('.folder-menu-path').title"),
            design,
          );
          await evaluate(
            el("copy-folder-path") +
              ".dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))",
          );
          await until("!" + el("folder-menu"));
          await evaluate(
            "document.querySelector('nav [data-single=true]').click()",
          );
          for (const decision of ["cancel", "confirm"]) {
            await press("relink-project");
            execFileSync(
              "powershell.exe",
              [
                "-NoProfile",
                "-File",
                "verification/native.ps1",
                "-AppPid",
                String(child.pid),
                "-Fixture",
                relocated,
                "-Relink",
              ],
              { windowsHide: true, timeout: 15000 },
            );
            await until("!!document.querySelector('dialog.relink[open]')");
            assert.deepEqual(
              await evaluate(
                "Array.from(document.querySelectorAll('dialog.relink code'),n=>n.textContent)",
              ),
              [design, relocated],
            );
            await press("relink-" + decision);
            await until("!document.querySelector('dialog.relink')");
            if (decision === "cancel")
              assert.equal(run("roots")[0].root.path, design);
          }
        }
        await until(
          "document.querySelector('article code')?.textContent===" +
            JSON.stringify(relocated) +
            " && !document.querySelector('[role=status]')",
        );
        assert.equal(
          await evaluate("document.querySelector('.card').dataset.checkout"),
          rows[0].candidate.id,
        );
        return;
      }
      await until(
        "document.querySelectorAll('.card').length===1 && !!document.querySelector('article code') && !document.querySelector('[role=status]')",
      );
      // Initial reconciliation invalidates open drafts. Wait for the
      // fixture's background checks to settle before starting the review.
      await until(el("coverage") + "?.textContent.includes('1 of 1 checked')");
      await press("review-cleanup");
      await until(el("cleanup-entry") + "?.dataset.directory==='true'");
      assert.equal(
        await evaluate(
          "document.querySelectorAll('[data-testid=cleanup-entry]').length",
        ),
        recommended ? 2 : 1,
      );
      assert(
        await evaluate(
          "Array.from(document.querySelectorAll('[data-testid=cleanup-entry]')).every(input=>input.checked)",
        ),
      );
      assert(
        !(await evaluate(
          "!!" + el("cleanup-review") + " || !!" + el("cleanup-confirm"),
        )),
      );
      assert(!(await evaluate(el("cleanup-apply") + ".disabled")));
      assert.equal(await evaluate(el("cleanup-evidence") + ".open"), false);
      const body = await evaluate(el("preview-report") + ".innerText");
      assert.doesNotMatch(
        body,
        /No first commit|\bGit\b|HEAD|Expires|Index stamp|operation ID/i,
      );
      assert.equal(await evaluate("!!" + el("cleanup-warning")), false);
      assert(
        await evaluate(
          el("preview-report") +
            ".offsetWidth<=520 && " +
            el("preview-report") +
            ".offsetHeight<400",
        ),
      );
      await evaluate(el("cleanup-evidence") + ".open=true");
      assert(
        (await evaluate(el("cleanup-evidence") + ".textContent")).includes(
          "Index stamp",
        ),
      );
      await evaluate(el("cleanup-evidence") + ".open=false");
      // The review is a summary; the item list is only in the details.
      assert(!body.includes(dependencyFolder));
      assert(
        (await evaluate(el("cleanup-items") + ".textContent")).includes(
          dependencyFolder,
        ),
      );
      assert(body.includes("deleted and can be rebuilt"));
      assert(!(await evaluate("!!" + el("keep-output-copy"))));
      assert(!body.includes("quarantine-"));
      if (process.env.PA_CLEANUP_CAPTURE === "1")
        await captureFixture(command, evaluate, "build-review", true);
      const fileDetails =
        /index\.js|\.package-lock|\.cargo-lock|CACHEDIR\.TAG|invoked\.timestamp|\.fingerprint|bin-sample|sample\.d|python\.exe|pyvenv\.cfg|activate\.fish/;
      assert.doesNotMatch(body, fileDetails);
      assert(existsSync(join(repo, dependencyFolder, dependencyFile)));
      if (recommended) {
        await evaluate(
          "Array.from(document.querySelectorAll('.output-row')).find(label=>label.querySelector('strong').textContent==='target').querySelector('input').click()",
        );
        await until(
          "document.querySelectorAll('[data-testid=cleanup-entry]:checked').length===1",
        );
      }
      if (recommended) {
        const impact = await evaluate(el("move-impact") + ".innerText");
        assert(impact.includes("deleted"));
        const changed = join(repo, dependencyFolder, dependencyFile);
        // A tool reinstalls the folder after review: same name and files, a
        // new folder. Writes inside a reviewed unit are accepted; a replaced
        // folder is not the one that was reviewed.
        const folder = join(repo, dependencyFolder);
        renameSync(folder, folder + ".old");
        mkdirSync(folder);
        for (const name of readdirSync(folder + ".old"))
          renameSync(join(folder + ".old", name), join(folder, name));
        rmSync(folder + ".old", { recursive: true });
        await press("cleanup-apply");
        // PA-I72: the accepted list runs item by item. The replaced folder
        // is not the one reviewed, so it alone is kept and reported; the
        // run still finishes and shows its result.
        await finishCleanup();
        assert(existsSync(changed));
        const summary = await evaluate(
          "document.querySelector('[data-testid=cleanup-notice]').innerText",
        );
        assert.match(summary, /node_modules/);
        console.log(
          "Replaced build kept and reported on its own; the run finished",
        );
        return;
      }
      if (cargoCleanup) {
        await press("close-report");
        await until("!document.querySelector('dialog[open]')");
        assert(existsSync(join(repo, dependencyFolder, dependencyFile)));
        await press("review-cleanup");
        await until(el("cleanup-entry") + "?.checked");
      }
      if (pythonCleanup) {
        await press("cleanup-entry");
        await until(el("cleanup-apply") + ".disabled");
        assert(existsSync(join(repo, dependencyFolder, dependencyFile)));
        await press("cleanup-entry");
      }
      if (alreadyAbsent) renameSync(join(repo,dependencyFolder),join(dir,"moved-by-tool"));
      await press("cleanup-apply");
      await finishCleanup();
      await until("!!" + el("cleanup-success"));
      if (alreadyAbsent) {
        assert.match(await evaluate(el("cleanup-summary")+".textContent"), /1 folder already gone/);
        assert(!(await evaluate("!!"+el("cleanup-failure"))));
        return;
      }
      assert.doesNotMatch(
        await evaluate(el("cleanup-receipt") + ".innerText"),
        /Receipt file|Free before|Free after|Index stamp/,
      );
      assert.equal(await evaluate(el("cleanup-success") + ".open"), false);
      assert.doesNotMatch(
        await evaluate(el("cleanup-receipt") + ".innerText"),
        fileDetails,
      );
      assert(!(await evaluate("!!" + el("cleanup-failure"))));
      await checkSpace(true);
      return;
    }
    if (emptyRoot) {
      await until(
        "!!document.querySelector('nav [data-single=false]') && !document.querySelector('[role=status]')",
      );
      const selectRoot = (path) =>
        evaluate(
          "[...document.querySelectorAll('nav button')].find(n=>n.title===" +
            JSON.stringify(path) +
            ").click()",
        );
      const button = "document.querySelector('[data-testid=add-from-root]')";
      await selectRoot(b);
      await until(
        "document.querySelector('nav')?.innerText.toLowerCase().includes('unavailable')",
      );
      await until(
        "document.querySelector('.library-empty h3')?.textContent==='Scan incomplete'",
      );
      assert(!(await evaluate("!!" + button)));
      assert(
        await evaluate(
          "document.querySelector('.location')?.innerText.includes('Retry')",
        ),
      );
      await selectRoot(a);
      for (const cancel of [true, false]) {
        await until("!!" + button);
        await evaluate(button + ".click()");
        execFileSync(
          "powershell.exe",
          [
            "-NoProfile",
            "-File",
            "verification/native.ps1",
            "-AppPid",
            String(child.pid),
            "-Fixture",
            design,
            "-Individual",
            "-CheckStart",
            ...(cancel ? ["-Cancel"] : []),
          ],
          { windowsHide: true, timeout: 15000 },
        );
        if (cancel) assert.equal(run("roots").length, 2);
      }
      await until(
        "document.querySelector('article code')?.textContent===" +
          JSON.stringify(design),
      );
      assert.equal(run("search").length, 1);
      return;
    }
    if (individual) {
      const press = async (id) => {
        const selector =
          "document.querySelector('[data-testid=" + id + "]:not(:disabled)')";
        await until("!!" + selector);
        await evaluate(selector + ".click()");
      };
      if (!reopened) {
        await press("add-project-empty");
        execFileSync(
          "powershell.exe",
          [
            "-NoProfile",
            "-File",
            "verification/native.ps1",
            "-AppPid",
            String(child.pid),
            "-Fixture",
            design,
            "-Individual",
          ],
          { windowsHide: true, timeout: 15000 },
        );
      }
      await until(
        "document.querySelectorAll('.card').length===1 && !!document.querySelector('nav [data-single=true]') && !!document.querySelector('article code') && !document.querySelector('[role=status]')",
      );
      assert.equal(
        await evaluate("document.querySelector('article code').textContent"),
        design,
      );
      assert(
        !(await evaluate(
          "!!document.querySelector('[data-testid=review-cleanup],[data-testid=removal-start],[data-testid=root-options]')",
        )),
      );
      const [root] = run("roots");
      assert(
        await evaluate("!!document.querySelector('[data-testid=add-project]')"),
      );
      assert(root.root.single && root.root.path === design);
      assert.equal(
        await evaluate("document.querySelector('.card').dataset.checkout"),
        root.root.id,
      );
      if (!reopened) {
        await until(
          "document.querySelector('.location')?.innerText.includes('Single project')",
        );
        await press("older");
        await until(
          "document.querySelector('.age-row')?.innerText.includes('Mosaic')",
        );
        await press("all-projects");
        await press("archive-start");
        await until(ZIP_ONLY);
        await press("archive-apply");
        await checkSpace();
        await press("archive-close");
        await press("archive-history");
        await press("archive-restore");
        await press("restore-confirm");
        await until(
          "!!document.querySelector('[data-testid=restore-result] code')",
        );
        const copy = await evaluate(
          "document.querySelector('[data-testid=restore-result] code').textContent",
        );
        assert(copy.startsWith(env.PROJECTARIUM_HOME));
        for (const name of ["design.xcf", join("Studies", "README.md")])
          assert.deepEqual(
            readFileSync(join(copy, name)),
            readFileSync(join(design, name)),
          );
      } else {
        await evaluate(
          "document.querySelector('nav [data-single=true]').click()",
        );
        await press("forget-project");
        await until("!!document.querySelector('dialog[open] .primary')");
        await evaluate(
          "document.querySelector('dialog[open] .primary').click()",
        );
        await until(
          "!!document.querySelector('[data-testid=add-project-empty]')",
        );
        assert.equal(run("search").length, 0);
      }
      return;
    }
    if (keeperTest) {
      await keeperWalk(rows, evaluate, until, reopened);
      return;
    }
    if (triage) {
      await triageWalk(rows, command, evaluate, until, filter);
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
        if (unique) {
          await press("duplicates");
          await until("document.querySelectorAll('.duplicate-row').length===2");
          await evaluate(
            "document.querySelector('[data-testid=duplicate-copy][data-checkout=\"" +
              original +
              "\"]').click()",
          );
          await until(
            "document.querySelector('article code')?.textContent===" +
              JSON.stringify(repo),
          );
          await press("removal-start");
          await ready("removal-keeper");
          await filter("[data-testid=removal-keeper]", keeper);
          await press("removal-review");
          await until(
            "document.querySelector('dialog.removal [role=alert]')?.innerText.includes('missing from the keeper')",
          );
          assert(!(await evaluate("!!" + el("removal-apply"))));
          await evaluate(el("inspect-original") + ".click()");
          execFileSync(
            "powershell.exe",
            [
              "-NoProfile",
              "-File",
              "verification/native.ps1",
              "-AppPid",
              String(child.pid),
              "-Fixture",
              repo,
              "-Explorer",
            ],
            { windowsHide: true, timeout: 15000 },
          );
          await evaluate(el("removal-close") + ".click()");
          await until(
            "!document.querySelector('dialog[open]') && document.querySelectorAll('.duplicate-row').length===2",
          );
          return;
        }
        if (upgrade) {
          await press("review-cleanup");
          // 0.2.0 asked which preview to open; later versions open the report.
          await until(
            "!!" + el("preview-report") + " || (" + el("preview-artifacts") + "?.click(), false)",
          );
          await ready("preview-report");
          assert(
            (await evaluate(el("preview-report") + ".textContent")).includes(
              repo,
            ),
          );
          await press("close-report");
        }
        await press("archive-start");
        await until(ZIP_ONLY);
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
            /\d{8}-[^\\/]+\.zip/.test(text),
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
      await evaluate(
        "[...document.querySelectorAll('.card')].find(c=>c.title.endsWith('copy-0')).click()",
      );
      await until(
        "document.querySelector('article code')?.innerText.endsWith('copy-0')",
      );
      await clickTest("keeper-toggle");
      await clickTest("keeper-confirm");
      await until("!!document.querySelector('.card .keeper-tag')");
      const started = performance.now();
      await clickTest("origin-notice");
      await until(
        "document.querySelectorAll('[data-testid=compare-copy]').length===5",
      );
      assert(
        await evaluate(
          "Array.from(document.querySelectorAll('[data-testid=compare-copy]')).every(b=>b.textContent.includes('Last write')&&b.textContent.includes('Last commit'))",
        ),
      );
      assert(
        await evaluate(
          "document.querySelector('.compare-row code').innerText.endsWith('copy-3')",
        ),
      );
      assert(
        await evaluate(
          "document.querySelector('.comparison .keeper-tag')?.closest('button').innerText.includes('copy-0')",
        ),
      );
      assert(
        !(await evaluate(
          "!!document.querySelector('.comparison input:checked')",
        )),
      );
      await until(
        "document.querySelector('article code')?.innerText.endsWith('copy-3')",
      );
      console.log(
        "Notice to edited copy (ms)",
        Math.round(performance.now() - started),
      );
      await clickTest("review-cleanup");
      await until("!!document.querySelector('[data-testid=close-report]')");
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
      await clickTest("all-projects");
      await evaluate(
        "[...document.querySelectorAll('nav button')].find(b=>b.title===" +
          JSON.stringify(a) +
          ").click()",
      );
      await filter("input[type=search]", "copy");
      await until("document.querySelectorAll('.card').length===3");
      await clickTest("older");
      await until("!!document.querySelector('[data-testid=clear-age]')");
      await evaluate(
        "document.querySelector('[data-testid=clear-age]').focus()",
      );
      for (const type of ["rawKeyDown", "keyUp"])
        await command("Input.dispatchKeyEvent", {
          type,
          key: " ",
          code: "Space",
          windowsVirtualKeyCode: 32,
        });
      await until("document.querySelectorAll('.card').length===3");
      assert.equal(
        await evaluate("document.querySelector('input[type=search]').value"),
        "copy",
      );
      assert.equal(
        await evaluate("document.querySelector('nav .active').title"),
        a,
      );
      await clickTest("all-projects");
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
    if (shelfCheck) {
      await shelfWalk({
        evaluate,
        until,
        home: env.PROJECTARIUM_HOME,
        scratch: dir,
        capture: (name) => captureFixture(command, evaluate, name),
      });
      console.log("Archive section: dropped ZIP, browse, search, preview and moved out OK");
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
      await until(ZIP_ONLY);
      assert(
        await evaluate(
          "!document.querySelector('[data-testid=archive-exclude]').checked",
        ),
      );
      await press("archive-exclude");
      await until(ZIP_ONLY);
      await press("archive-apply");
      await until("!!document.querySelector('[data-testid=archive-receipt]')");
      await checkSpace();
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
      // Secret files never go into an archive; the source keeps them.
      assert(!existsSync(join(restored, ".env.local")));
      assert.equal(readFileSync(join(repo, ".env.local"), "utf8"), "protected");
      assert.deepEqual(
        readFileSync(join(restored, ".git", "index")),
        readFileSync(join(repo, ".git", "index")),
      );
      assert(!existsSync(join(restored, "target/debug/.cargo-lock")));
      assert(existsSync(join(repo, "target/debug/.cargo-lock")));
      console.log(
        "Native archive omission, history, verification and confirmed restore OK",
      );
      // PA-I72, the default archive: Deep clean, verified ZIP, folder deleted.
      // Private files go into the ZIP since the folder goes.
      await press("archive-close");
      // Opened from the project's right-click menu (PA-I72).
      await evaluate(
        "document.querySelector('.card[aria-pressed=true]').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true,clientX:300,clientY:240}))",
      );
      await until("!!document.querySelector('[data-testid=archive-folder]:not(:disabled)')");
      await press("archive-folder");
      await until(
        "document.querySelector('[data-testid=archive-clean-squeaky]')?.checked && !!document.querySelector('[data-testid=archive-remove]')",
      );
      // History that exists only here is pointed out, and deletion is then
      // the user's explicit choice.
      assert(await evaluate("!!document.querySelector('[data-testid=archive-history-warning]')"));
      await until(
        "(()=>{const r=document.querySelector('[data-testid=archive-remove]');if(!r.checked)r.click();return r.checked})()",
      );
      await press("archive-apply");
      await until(
        "!!document.querySelector('[data-testid=archive-removed],dialog.archive [role=alert]')",
      );
      const problem = await evaluate(
        "document.querySelector('dialog.archive [role=alert]')?.innerText",
      );
      assert(!problem, problem);
      assert.match(
        await evaluate(
          "document.querySelector('[data-testid=archive-removed]').textContent",
        ),
        /Project folder deleted/,
      );
      assert(!existsSync(repo));
      const bundles = readdirSync(join(env.PROJECTARIUM_HOME, "Archives"))
        .filter((entry) => entry.startsWith("archive-"))
        .map((entry) => join(env.PROJECTARIUM_HOME, "Archives", entry));
      const newest = bundles
        .map((b) => [statSync(b).mtimeMs, b])
        .sort((x, y) => y[0] - x[0])[0][1];
      const packed = JSON.parse(
        readFileSync(join(newest, "manifest.json"), "utf8"),
      ).files.map((m) => m.path);
      // Private files never go into the ZIP; they are kept beside it.
      assert(!packed.includes(".env.local"));
      assert.equal(
        readFileSync(join(newest, "private", ".env.local"), "utf8"),
        "protected",
      );
      assert(!packed.some((m) => m.startsWith("target/") || m.startsWith(".git/")));
      await press("archive-close");
      console.log("Deep clean, ZIP and folder deletion archive OK");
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
      if (reviewSpeed) {
        for (const pass of ["first", "repeat"]) {
          await evaluate(
            "document.querySelector('.card').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:400,clientY:240}))",
          );
          await ready("deep-clean-folder");
          const start = performance.now();
          await button("deep-clean-folder");
          await ready("cleanup-apply");
          const elapsed = Math.round(performance.now() - start);
          const count = await evaluate(
            "document.querySelectorAll('[data-testid=cleanup-entry]:checked').length",
          );
          const reused = await evaluate(
            "Number(document.querySelector('[data-testid=inventory-source]').dataset.reused)",
          );
          console.log("Deep clean ready (ms)", pass, elapsed, "selected", count, "reused", reused);
          // Five compiler/build units, three ignored files, ten ignored folders.
          assert.equal(count, 18);
          if (pass === "repeat") {
            assert.equal(reused, 1);
            await button("recheck-output");
            await until("document.querySelector('[data-testid=inventory-source]')?.dataset.reused==='0'");
            await ready("cleanup-apply");
            assert.equal(await evaluate(
              "document.querySelectorAll('[data-testid=cleanup-entry]:checked').length",
            ), count);
          }
          await button("close-report");
          await until("!document.querySelector('[data-testid=close-report]')");
        }
        return;
      }
      const action = async (mode, source) => {
        await ready("review-cleanup");
        await button("review-cleanup");
        if (mode === "squeaky") {
          await ready("preview-squeaky");
          await button("preview-squeaky");
          await until(
            "document.querySelector('[data-testid=preview-report]')?.dataset.mode==='squeaky'",
          );
          // Both scopes' totals side by side, with what Deep clean adds
          // marked (PA-I72).
          await until(
            "!/…/.test(document.querySelector('[data-testid=preview-artifacts-total]')?.textContent??'…') && !!document.querySelector('[data-testid=deep-extra]') && !!document.querySelector('[data-testid=deep-only]')",
          );
          console.log("Clean and Deep clean totals side by side OK");
        }
        await ready("cleanup-entry");
        if (mode === "artifacts") {
          // Cargo and four compiler units share one confirmation.
          assert(
            !(await evaluate(
              "document.querySelector('[data-testid=cleanup-evidence]').open",
            )),
          );
        }
        const entries = await evaluate(
          "document.querySelectorAll('[data-testid=cleanup-entry]').length",
        );
        if (mode === "artifacts") assert.equal(entries, 5);
        else {
          assert.equal(entries, 3);
          assert.match(
            await evaluate(
              "document.querySelector('[data-testid=cleanup-ready]').innerText",
            ),
            /21 bytes to the Recycle Bin/,
          );
          if (process.env.PA_CLEANUP_CAPTURE === "1")
            await captureFixture(command, evaluate, "deep-review", true);
        }
        // Everything offered starts ticked, Deep clean included.
        assert(
          await evaluate(
            "[...document.querySelectorAll('[data-testid=cleanup-entry]')].every(i=>i.checked)",
          ),
        );
        assert.equal(
          await evaluate(
            "document.querySelector('[data-testid=cleanup-apply]').disabled",
          ),
          false,
        );
        const review = await evaluate(
          "document.querySelector('dialog.cleanup').textContent",
        );
        assert(
          review.includes(repo) &&
            (mode === "artifacts"
              ? review.includes("deleted and can be rebuilt")
              : review.includes("Recycled files still use space")) &&
            review.includes(source.split("/").at(-1)),
        );
        assert(
          !(await evaluate(
            "!!document.querySelector('[data-testid=cleanup-phrase],[data-testid=cleanup-confirm]')",
          )),
        );
        await ready("cleanup-apply");
        await button("cleanup-apply");
        await finishCleanup();
        // PA-8.4: what only .gitignore names goes to the Recycle Bin.
        if (mode === "artifacts") await checkSpace(true);
        assert(
          (
            await evaluate(
              "document.querySelector('[data-testid=cleanup-summary]').textContent",
            )
          ).includes(mode === "artifacts" ? "reclaimed" : "to the Recycle Bin"),
        );
        assert(!existsSync(join(repo, source)));
        await button("cleanup-close");
        await until("!document.querySelector('dialog[open]')");
      };
      await action("artifacts", "target");
      for (const folder of ["bin", "obj", "build", ".dart_tool"]) {
        assert(!existsSync(join(repo, folder)), folder);
      }
      assert.equal(readFileSync(join(repo, "App.cs"), "utf8"), "keep");
      await new Promise((resolve) => setTimeout(resolve, 1000));
      await until("!document.querySelector('[role=status]')");
      await action("squeaky", "scratch.tmp");
      for (const suffix of ["", "-wal", "-shm", "-journal"]) {
        assert.equal(readFileSync(join(repo, "data", "demo.sqlite" + suffix), "utf8"), "keep");
      }
      console.log("Ignored database, write-ahead log, shared memory and journal preserved");
      for (const folder of ["sub", "nested dir"]) {
        assert(!existsSync(join(repo, folder, "scratch.tmp")));
        assert.equal(
          readFileSync(join(repo, folder, "notes.txt"), "utf8"),
          "keep",
        );
      }
      assert.equal(readFileSync(join(repo, ".env.local"), "utf8"), "protected");
      assert.equal(
        readFileSync(join(repo, "reference", "scratch.tmp"), "utf8"),
        "unique",
      );
      // Whatever was inside target went with it.
      assert(!existsSync(join(repo, "target")));
      console.log(
        "PA-3.1 and PA-3.2 native recommended output, manual scratch selection, deliberate confirmation and receipt OK",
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
      "document.querySelectorAll('.card').length===1 && document.querySelector('article h1')?.innerText==='Notes'",
    );
    assert.equal(
      await evaluate(
        "document.querySelectorAll('article img,article script,article a').length",
      ),
      0,
    );
    // README tables render as tables; their links stay inert text.
    await until(
      "document.querySelector('article .md-table td strong')?.innerText==='ready'",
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
      "document.querySelectorAll('.card').length===1 && document.querySelector('article h1')?.innerText==='Notes'",
    );
    await evaluate("document.querySelector('[data-testid=older]').click()");
    await until("document.querySelectorAll('.card').length===3");
    await filter("[data-testid=activity-filter]", "quiet");
    await until(
      "document.querySelectorAll('.card').length===1 && document.querySelector('article h1')?.innerText==='Notes'",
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
    await evaluate(
      "document.querySelector('[data-testid=all-projects]').click()",
    );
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
    await until(
      "document.querySelector('[data-testid=preview-report]')?.dataset.mode==='squeaky'",
    );
    await until("document.querySelectorAll('.inspection').length===3");
    const squeaky = await report();
    for (const wanted of [
      "scratch.tmp",
      ".env.local",
      "reference/secret",
      "Sizes are file sizes",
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
      await folderMenuWalk(command, evaluate, until, native);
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
      // Standalone folders and nested repositories are on for a new root.
      assert(picked.folders && picked.nested);
      await button("root-options");
      await until("!!document.querySelector('[data-testid=root-save]')");
      await evaluate(
        "document.querySelector('dialog[open] input[type=checkbox]').click()",
      );
      await button("root-save");
      await until(
        "document.querySelector('.location')?.innerText.includes('Git only') && !document.querySelector('[role=status]')",
      );
      assert(!run("roots").find((r) => r.root.id === picked.id).root.folders);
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
    if (child.pid && child.exitCode === null) {
      // Allow the fixture WebView to release profile locks and flush settings
      // before deleting the disposable directory or running an upgrade.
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
    }
    await delay(900);
  }
}
let walkFailure;
try {
  if (relink) {
    mkdirSync(design, { recursive: true });
    mkdirSync(b);
    writeFileSync(join(design, "picture.xcf"), "original");
    const root = run("add-project", design);
    assert.equal(run("scan")[0].outcome, "complete");
    const rows = run("search");
    renameSync(design, relocated);
    const before = digest();
    assert.equal(run("scan")[0].outcome, "unavailable");
    await desktop(rows);
    await desktop(rows, undefined, true);
    const [project] = run("search", "Renamed");
    assert.equal(project.candidate.id, root.id);
    assert.equal(project.candidate.path, relocated);
    assert.equal(run("search", "Mosaic").length, 0);
    assert.equal(digest(), before);
    console.log(
      "Relink picker cancel, confirm, restart, CLI identity and unchanged source hashes OK",
    );
  } else if (historyCheck || continuity || retryRoot) {
    const old = new Date(Date.now() - 86400000 * 800);
    gitEnv.GIT_AUTHOR_DATE = gitEnv.GIT_COMMITTER_DATE = old.toISOString();
    const roots = historyCheck
      ? [a, b]
      : retryRoot
        ? [a, b, join(dir, "Studio three")]
        : [a];
    const projects = historyCheck
      ? twins
      : retryRoot
        ? roots.map((p) => join(p, "Sample"))
        : [
            ...Array.from({ length: 35 }, (_, i) => join(a, "Batch " + i)),
            join(dir, "extra"),
          ];
    for (const path of projects) {
      doc(path, "Local sample");
      git(path, "init", "-q", "-b", "main");
      writeFileSync(join(path, "Cargo.toml"), "[workspace]");
      writeFileSync(join(path, ".gitignore"), "/target/\n");
      mkdirSync(join(path, "target/debug"), { recursive: true });
      writeFileSync(join(path, "target/debug/.cargo-lock"), "");
      for (const file of ["README.md", "Cargo.toml", ".gitignore"])
        utimesSync(join(path, file), old, old);
      git(path, "add", ".");
      git(path, "commit", "-qm", "Workspace");
    }
    const sources = () =>
      projects.map((p) => [
        treeHash(join(p, ".git")),
        ...["README.md", "Cargo.toml", ".gitignore"].map((f) =>
          fileHash(join(p, f)),
        ),
      ]);
    const before = sources();
    for (const r of roots) run("add", r);
    run("scan");
    if (retryRoot) renameSync(b, join(dir, "offline"));
    const rows = run("search");
    await desktop(rows);
    if (historyCheck) await desktop(rows, undefined, true);
    assert.deepEqual(sources(), before);
    if (continuity) {
      const receipts = readdirSync(env.PROJECTARIUM_HOME).filter((n) =>
        n.startsWith("cleanup-"),
      );
      assert.equal(receipts.length, 1);
      const moved = receipts.flatMap(
        (n) =>
          JSON.parse(
            readFileSync(
              join(env.PROJECTARIUM_HOME, n, "receipt.jsonl"),
              "utf8",
            )
              .trim()
              .split("\n")
              .at(-1),
          ).items,
      );
      assert.equal(new Set(moved.map((i) => i.entry.checkout_id)).size, 35);
      assert(
        moved.every(
          (i) =>
            i.status === "deleted" &&
            !i.entry.destination &&
            !existsSync(i.entry.source),
        ),
      );
      assert(existsSync(join(dir, "extra", "target/debug/.cargo-lock")));
    }
    console.log("Source and Git hashes unchanged");
  } else if (pa810) {
    setupFixtures(pa810, { a, b, git, doc, gitEnv });
    const before = digest();
    run("add", a);
    run("scan");
    // Saved activity and sizes, as after an earlier session.
    if (pa810 !== "pane") run("index");
    await desktop(run("search"));
    if (pa810 === "pane" || pa810 === "menu" || pa810 === "update") assert.equal(digest(), before);
    console.log("PA-8.10 " + pa810 + " walk and disposable fixtures OK");
  } else if (outputSizes) {
    mkdirSync(b, { recursive: true });
    const old = new Date(Date.now() - 86400000 * 800);
    gitEnv.GIT_AUTHOR_DATE = gitEnv.GIT_COMMITTER_DATE = old.toISOString();
    for (const [name, bytes] of [
      ["Small", 800 * 1024],
      ["Big", 4 * 1024 * 1024],
      ["Uncertain", 1],
      ["Recent", 6 * 1024 * 1024],
    ]) {
      const path = join(a, name);
      doc(path, "Sample project");
      git(path, "init", "-q", "-b", "main");
      mkdirSync(join(path, "target/debug"), { recursive: true });
      writeFileSync(join(path, "target/debug/main.rs"), Buffer.alloc(bytes));
      if (name !== "Uncertain")
        writeFileSync(join(path, "Cargo.toml"), "[workspace]");
      if (name !== "Recent")
        for (const file of [
          "README.md",
          "Cargo.toml",
          "target/debug/main.rs",
        ]) {
          if (existsSync(join(path, file)))
            utimesSync(join(path, file), old, old);
        }
      git(path, "add", ".");
      git(path, "commit", "-qm", "Tracked project");
    }
    const before = digest();
    run("add", a);
    run("scan");
    await desktop(run("search"));
    assert.equal(digest(), before);
    console.log(
      "Scoped ranking, cancellation, protected output Explorer, ZIP impact and unchanged source hashes OK",
    );
  } else if (dependencies) {
    git(repo, "init", "-q", "-b", "main");
    const source = join(repo, dependencyFolder);
    writeFileSync(join(repo, ".gitignore"), "/" + dependencyFolder + "/\n");
    if (cargoCleanup) {
      mkdirSync(join(repo, "src"));
      writeFileSync(join(repo, "src/main.rs"), "fn main() {}\n");
      writeFileSync(
        join(repo, "Cargo.toml"),
        '[package]\nname = "sample"\nversion = "0.1.0"\nedition = "2021"\n',
      );
      git(repo, "add", ".gitignore", "Cargo.toml", "src/main.rs");
      git(repo, "commit", "-qm", "First commit");
      const profile = join(source, "debug");
      const fingerprint = join(profile, ".fingerprint/sample-123456789abcdef0");
      mkdirSync(fingerprint, { recursive: true });
      mkdirSync(join(profile, "deps"));
      writeFileSync(
        join(source, "CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
      );
      const incremental = join(profile, "incremental/sample-2scsx2uyrwl3i");
      const working = join(incremental, "s-hp7e3coelx-0xo9kc4-working");
      mkdirSync(working, { recursive: true });
      writeFileSync(join(incremental, "s-hp7e3coelx-0xo9kc4.lock"), "");
      writeFileSync(
        join(working, "dep-graph.part.bin"),
        Buffer.concat([
          Buffer.from([82, 83, 73, 67, 0, 0, 1]),
          Buffer.alloc(8 * 1024 * 1024, 1),
        ]),
      );

      writeFileSync(
        join(fingerprint, "invoked.timestamp"),
        "This file has an mtime of when this was started.",
      );
      writeFileSync(
        join(fingerprint, "output-bin-sample"),
        JSON.stringify({
          $message_type: "diagnostic",
          level: "error",
          message: "failed",
        }),
      );
      writeFileSync(
        join(source, dependencyFile),
        "target/debug/deps/sample.d: src/main.rs\n",
      );
    } else if (recommended) {
      const project = {
        name: "studio",
        version: "1.0.0",
        dependencies: { demo: "^1.0.0" },
      };
      const demo = {
        version: "1.2.3",
        integrity: "sha512-" + "A".repeat(86) + "==",
      };
      writeFileSync(join(repo, ".gitignore"), "/node_modules/\n/target/\n");
      writeFileSync(join(repo, "Cargo.toml"), "[workspace]\n");
      mkdirSync(join(repo, "target/debug"), { recursive: true });
      writeFileSync(join(repo, "target/debug/.cargo-lock"), "");
      writeFileSync(join(repo, "package.json"), JSON.stringify(project));
      writeFileSync(
        join(repo, "package-lock.json"),
        JSON.stringify({
          ...project,
          lockfileVersion: 2,
          requires: true,
          packages: { "": project, "node_modules/demo": demo },
          dependencies: { demo },
        }),
      );
      mkdirSync(join(source, "demo"), { recursive: true });
      writeFileSync(
        join(source, "demo/package.json"),
        JSON.stringify({ name: "demo", version: demo.version, main: "index" }),
      );
      writeFileSync(join(source, dependencyFile), "module.exports = 42;");
    } else if (pythonCleanup) {
      execFileSync("python", ["-I", "-m", "venv", "--without-pip", source], {
        cwd: dir,
        windowsHide: true,
      });
    } else {
      mkdirSync(join(source, "demo/node_modules/@scope/helper/dist"), {
        recursive: true,
      });
      writeFileSync(
        join(repo, "package.json"),
        JSON.stringify({ name: "studio", dependencies: { demo: "1.0.0" } }),
      );
      writeFileSync(
        join(source, ".package-lock.json"),
        JSON.stringify({
          name: "studio",
          requires: true,
          lockfileVersion: 3,
          packages: {
            "node_modules/demo": { version: "1.0.0" },
            "node_modules/demo/node_modules/@scope/helper": {
              version: "1.0.0",
            },
          },
        }),
      );
      writeFileSync(
        join(source, "demo/package.json"),
        JSON.stringify({
          name: "demo",
          version: "1.0.0",
          main: "index.js",
          dependencies: { "@scope/helper": "1.0.0" },
        }),
      );
      writeFileSync(join(source, dependencyFile), "export default 1");
      const dep = join(source, "demo/node_modules/@scope/helper");
      writeFileSync(
        join(dep, "package.json"),
        JSON.stringify({
          name: "@scope/helper",
          version: "1.0.0",
          exports: "./dist/index.js",
          types: "./dist/index.d.ts",
          browser: { "./dist/index.js": "./dist/browser.js" },
          imports: { "#core": "./dist/core.mts" },
        }),
      );
      writeFileSync(join(dep, "dist/index.js"), "export default 2");
      writeFileSync(
        join(dep, "dist/index.d.ts"),
        "export declare const n: number;",
      );
      writeFileSync(join(dep, "dist/browser.js"), "export default 3");
      writeFileSync(join(dep, "dist/core.mts"), "export default 4");
      writeFileSync(join(dep, "README.md"), "Fixture");
      writeFileSync(join(dep, "LICENSE"), "Fixture");
    }
    writeFileSync(join(repo, "draft.txt"), "uncommitted");
    if (!pythonCleanup && !cargoCleanup) git(repo, "add", "draft.txt");
    const contents = (tree) =>
      readdirSync(tree, { recursive: true })
        .sort()
        .map((name) => {
          const file = join(tree, name);
          return [name, statSync(file).isDirectory() ? null : fileHash(file)];
        });
    const before = contents(join(repo, ".git"));
    run("add", a);
    run("scan");
    await desktop(run("search"));
    // PA-I72: with --recommended the replaced folder is kept and reported.
    assert.equal(existsSync(source), recommended);
    if (recommended) {
      assert(existsSync(join(repo, "target/debug/.cargo-lock")));
      assert(existsSync(join(repo, "package-lock.json")));
    }
    assert.equal(readFileSync(join(repo, "draft.txt"), "utf8"), "uncommitted");
    assert(
      !readdirSync(env.PROJECTARIUM_HOME).some((n) =>
        n.startsWith("quarantine-"),
      ),
    );
    const ledger = join(
      env.PROJECTARIUM_HOME,
      readdirSync(env.PROJECTARIUM_HOME).find((n) => n.startsWith("cleanup-")),
      "receipt.jsonl",
    );
    const [plan, result, summary] = readFileSync(ledger, "utf8")
      .trim()
      .split("\n")
      .map((line) => JSON.parse(line));
    if (alreadyAbsent) {
      assert.equal(result.status,"already_absent");
      assert.equal(result.deleted_bytes,0);
      assert.equal(result.reclaimed_bytes,0);
      assert.deepEqual(summary.items,[result]);
      assert(existsSync(join(dir,"moved-by-tool",dependencyFile)));
      assert.deepEqual(contents(join(repo,".git")),before);
      console.log("Absent package folder acknowledged once, zero bytes claimed, moved folder untouched");
    } else {
      assert.equal(plan.entries.length, 1);
      const [entry] = plan.entries;
      assert(entry.directory && entry.source === source);
      if (recommended) {
        assert.equal(result.status, "blocked");
        assert.equal(result.deleted_bytes, 0);
        assert.deepEqual(contents(join(repo, ".git")), before);
        console.log("Replaced package folder kept and reported in the receipt");
      } else {
      assert.equal(result.status, "deleted");
      assert.equal(result.deleted_bytes, entry.bytes);
      assert(summary.permanent && result.reclaimed_bytes >= 0);
      if (cargoCleanup) assert(result.reclaimed_bytes >= 8 * 1024 * 1024);
      assert(!entry.destination);
      assert.deepEqual(result.entry, entry);
      assert.deepEqual(summary.items, [result]);
      assert.deepEqual(contents(join(repo, ".git")), before);
      console.log(
        "Native " +
          dependencyFolder +
          " permanent cleanup, receipt, no retained copy and unchanged Git hashes OK",
      );
      }
    }
  } else if (emptyRoot) {
    mkdirSync(b, { recursive: true });
    doc(design, "Selected artwork");
    doc(join(a, "Sibling"), "Unselected artwork");
    const before = digest();
    run("add", a);
    run("add", b);
    run("scan");
    assert.equal(run("search").length, 0);
    const disconnected = join(dir, "Disconnected");
    renameSync(b, disconnected);
    await desktop([]);
    renameSync(disconnected, b);
    assert.equal(run("roots").length, 3);
    assert.equal(run("search")[0].candidate.path, design);
    assert.equal(digest(), before);
    console.log(
      "Empty scan, picker starting folder, cancel and single project inclusion OK",
    );
  } else if (individual) {
    doc(join(design, "Studies"), "childonlyword");
    doc(b, "siblingword");
    writeFileSync(join(design, "design.xcf"), "privateartworkword");
    const daysAgo = (n) => new Date(Date.now() - 86400000 * n);
    utimesSync(join(design, "design.xcf"), daysAgo(390), daysAgo(390));
    utimesSync(
      join(design, "Studies", "README.md"),
      daysAgo(600),
      daysAgo(600),
    );
    const before = digest();
    await desktop([]);
    const rows = run("search");
    assert.equal(rows.length, 1);
    const id = rows[0].candidate.id;
    assert.equal(run("search", "osai")[0].candidate.id, id);
    for (const term of ["childonlyword", "privateartworkword", "siblingword"])
      assert.equal(run("search", term).length, 0);
    assert.equal(
      run("assess", id).last_write,
      Math.floor(statSync(join(design, "design.xcf")).mtimeMs / 1000),
    );
    await desktop(rows, undefined, true);
    const added = run("add-project", design);
    assert(added.single && added.id === id);
    assert.equal(run("scan", id)[0].outcome, "complete");
    assert.equal(run("search", "--root", id).length, 1);
    run("forget", id);
    assert.equal(run("roots").length, 0);
    assert.equal(digest(), before);
    console.log(
      "Single project picker, CLI scope, artwork age, full ZIP, restore, restart, forget and unchanged hashes OK",
    );
  } else if (triage) {
    const now = Date.now();
    const ago = (days) => new Date(now - days * 86400000);
    for (const [root, name, origin, write, commit] of triageCases) {
      const path = join(root, name);
      doc(path, "# " + name + "\n");
      git(path, "init", "-q", "-b", "main");
      // Match the index timestamp to the backdated file on clean copies.
      utimesSync(join(path, "README.md"), ago(write), ago(write));
      git(path, "-c", "core.autocrlf=false", "add", "README.md");
      gitEnv.GIT_AUTHOR_DATE = gitEnv.GIT_COMMITTER_DATE =
        ago(commit).toISOString();
      git(path, "commit", "-qm", "Synthetic history");
      if (origin)
        git(
          path,
          "config",
          "remote.origin.url",
          "https://example.invalid/sample/" + origin + ".git",
        );
      if (name === "Zephyr sandbox")
        writeFileSync(join(path, "pending.txt"), "uncommitted");
    }
    if (keeperTest) {
      for (const [folder, files] of [
        ["Model lab", [".project", ".classpath"]],
        ["Data lab", ["requirements.txt", "report.py"]],
        ["Notes lab", ["plan.md", "one.py", "two.py"]],
        ["Miscellaneous", ["one.py", "sheet.xlsx"]],
      ]) {
        mkdirSync(join(a, folder));
        for (const file of files) writeFileSync(join(a, folder, file), "");
      }
      for (const name of ["Early draft", "Empty scaffold"]) {
        const p = join(a, name);
        git(p, "init", "-q", "-b", "main");
        if (name === "Early draft") {
          writeFileSync(join(p, "draft.rs"), "// example");
          utimesSync(join(p, "draft.rs"), ago(455), ago(455));
        }
        utimesSync(p, ago(450), ago(450));
      }
    }
    const before = digest();
    run("add", a);
    run("add", b);
    assert(run("scan").every((e) => e.outcome === "complete"));
    const rows = run("search");
    assert.equal(rows.length, triageCases.length + (keeperTest ? 2 : 0));
    await desktop(rows);
    if (keeperTest) {
      await desktop(rows, undefined, true);
      run("add", a, "--folders");
      assert(run("scan").every((e) => e.outcome === "complete"));
      assert.deepEqual(
        run("search")
          .filter((r) => r.candidate.kind === "folder")
          .map((r) => r.candidate.path)
          .sort(),
        ["Data lab", "Model lab", "Notes lab"]
          .map((name) => join(a, name))
          .sort(),
      );
      console.log(
        "CLI opt-in adds three standalone projects and excludes loose files",
      );
    }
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
    if (unique) git(repo, "commit", "--allow-empty", "-qm", "Local work");
    const before = digest();
    const source = treeHash(repo);
    run("add", a);
    run("scan");
    const rows = run("search");
    assert.equal(rows.length, 2);
    await desktop(rows);
    if (unique)
      console.log(
        "Unique commit blocked, original opened in Explorer, comparison preserved",
      );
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
        assert.throws(
          () => install(candidate),
          (err) => err.status === 2,
        );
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
        (interrupted ? "Recovered interrupted upgrade " : "Installed ") +
          baseline +
          " → " +
          candidate +
          " persisted IDs, preferences, key, receipts and hashes; separate ZIP restore and original recovery OK",
      );
    }
    assert.equal(digest(), before);
    assert.deepEqual(
      run("search")
        .map((r) => r.candidate.id)
        .sort(),
      rows.map((r) => r.candidate.id).sort(),
    );
    console.log(
      unique
        ? "Both checkout identities and tree hashes unchanged"
        : "Recovered IDs and complete tree hashes unchanged",
    );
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
    process.argv.includes("--archive") ||
    shelfCheck
  ) {
    git(repo, "init", "-q");
    writeFileSync(join(repo, "Cargo.toml"), "[workspace]\n");
    writeFileSync(
      join(repo, ".gitignore"),
      "target/\n*.tmp\n.env*\nreference/\n" +
        (reviewSpeed ? "/cache*/\n" : process.argv.includes("--actions") ? "/data/\n" : ""),
    );
    git(repo, "-c", "core.autocrlf=false", "add", "Cargo.toml", ".gitignore");
    git(repo, "commit", "-qm", "fixture");
    mkdirSync(join(repo, "target/debug"), { recursive: true });
    writeFileSync(join(repo, "target/debug/.cargo-lock"), "");
    writeFileSync(join(repo, "target/personal.txt"), "keep");
    writeFileSync(join(repo, "scratch.tmp"), "scratch");
    writeFileSync(join(repo, ".env.local"), "protected");
    if (!process.argv.includes("--archive")) {
      for (const file of [
        "App.csproj",
        "App.cs",
        "bin/Debug/net8.0/App.dll",
        "bin/Debug/net8.0/App.deps.json",
        "obj/project.assets.json",
        "obj/Debug/net8.0/App.dll",
        "build.gradle.kts",
        "build/classes/java/main/App.class",
        "build/libs/demo.jar",
        "pubspec.yaml",
        ".dart_tool/package_config.json",
        ".dart_tool/flutter_build/hash/app.dill",
      ]) {
        const path = join(repo, file);
        mkdirSync(dirname(path), { recursive: true });
        writeFileSync(path, "keep");
      }
      if (reviewSpeed) {
        for (let i = 0; i < 10; i++) {
          mkdirSync(join(repo, "cache" + i));
          writeFileSync(join(repo, "cache" + i, "notes.tmp"), "sample");
        }
      }
      if (!reviewSpeed) {
        mkdirSync(join(repo, "data"));
        for (const suffix of ["", "-wal", "-shm", "-journal"]) {
          writeFileSync(join(repo, "data", "demo.sqlite" + suffix), "keep");
        }
      }
      // Exercise the real Shell parser with nested Git paths. Root files
      // alone never introduce a slash into a Windows checkout path.
      for (const folder of ["sub", "nested dir"]) {
        mkdirSync(join(repo, folder));
        writeFileSync(join(repo, folder, "scratch.tmp"), "scratch");
        writeFileSync(join(repo, folder, "notes.txt"), "keep");
      }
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
    if (reviewSpeed) assert.equal(original, digest());
    // The archive walk ends by archiving and deleting the project (PA-I72).
    if (process.argv.includes("--archive")) {
      assert(!existsSync(repo));
      assert(!readdirSync(dirname(repo)).some((n) => n.includes(".archived-")));
    }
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
      "# Notebook\nLunar nebula\n<script>throw 1</script>\n![image](https://invalid.invalid/image)\n\n| Board | Status |\n|:--|--:|\n| [Lunar](https://invalid.invalid) | **ready** |\n",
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
} catch (error) {
  walkFailure = error;
  throw error;
} finally {
  // WebView subprocesses can retain profile locks after the desktop exits.
  // Only retry disposal of this walk's own generated scratch directory.
  for (let attempt = 0; ; attempt++) {
    try {
      rmSync(dir, { recursive: true, force: true });
      break;
    } catch (error) {
      if (
        attempt >= 30 ||
        !["EBUSY", "EPERM", "ENOTEMPTY", "EACCES"].includes(error.code)
      ) {
        if (walkFailure) throw new AggregateError([walkFailure, error]);
        throw error;
      }
      await delay(1000);
    }
  }
}
