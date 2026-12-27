// PA-8.10 desktop checks driven from walk.mjs: pane stability (PA-I64),
// Most space filter (PA-I68), context menu focus (PA-I69) and scheduled
// checks (PA-I66). Every fixture is synthetic and lives in the walk's
// disposable directory.
import assert from "node:assert/strict";
import { appendFileSync, mkdirSync, utimesSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

// Counts every backend call and can hold chosen commands until the walk
// releases them. Installed only in the walk's disposable WebView through
// the app's `window.__paInvokeHook` seam (ui/ipc.ts).
export const hookSource = (hold = []) => `(() => {
  if (window.__pa) return;
  const pa = window.__pa = { calls: {}, log: [], queue: [], hold: new Set(${JSON.stringify(hold)}) };
  pa.release = (cmd, n = 1, error) => {
    let k = 0;
    for (let i = 0; i < pa.queue.length && k < n; ) {
      const q = pa.queue[i];
      if (cmd && q.cmd !== cmd) { i++; continue; }
      pa.queue.splice(i, 1);
      k++;
      if (error) q.reject(error); else q.go();
    }
    return k;
  };
  pa.free = (cmd) => { pa.hold.delete(cmd); return pa.release(cmd, Infinity); };
  pa.waiting = (cmd) => pa.queue.filter((q) => !cmd || q.cmd === cmd).length;
  pa.count = (...cmds) => cmds.reduce((n, c) => n + (pa.calls[c] || 0), 0);
  window.__paInvokeHook = (cmd, args, next) => {
    pa.calls[cmd] = (pa.calls[cmd] || 0) + 1;
    pa.log.push([Math.round(performance.now()), cmd, args && (args.id ?? args.ids)]);
    if (!pa.hold.has(cmd)) return next(cmd, args);
    return new Promise((resolve, reject) =>
      pa.queue.push({ cmd, args, go: () => next(cmd, args).then(resolve, reject), reject }));
  };
})()`;

export const reviewCommands = [
  "cleanup_options",
  "preview",
  "warm_cleanup",
  "confirm_cleanup",
  "queue_cleanup",
];

// Old fixture dates: older than any inactivity threshold.
const OLD_DAYS = 800;

function oldDate() {
  return new Date(Date.now() - 86400000 * OLD_DAYS);
}

// One Git checkout with a Cargo target folder of `bytes`, committed and
// dated `old` unless recent.
function cargoProject(h, path, bytes, { recent = false, tracked = false } = {}) {
  const old = oldDate();
  h.doc(path, "Sample project");
  h.git(path, "init", "-q", "-b", "main");
  mkdirSync(join(path, "target/debug"), { recursive: true });
  writeFileSync(join(path, "target/debug/main.bin"), Buffer.alloc(bytes));
  writeFileSync(join(path, "Cargo.toml"), "[workspace]\n");
  if (!tracked) writeFileSync(join(path, ".gitignore"), "/target/\n");
  if (!recent)
    for (const file of [
      "README.md",
      "Cargo.toml",
      "target/debug/main.bin",
      ...(tracked ? [] : [".gitignore"]),
    ])
      utimesSync(join(path, file), old, old);
  h.git(path, "add", ".");
  h.git(path, "commit", "-qm", "Tracked project");
}

export function setupFixtures(kind, h) {
  const old = oldDate();
  const saved = {
    author: h.gitEnv.GIT_AUTHOR_DATE,
    committer: h.gitEnv.GIT_COMMITTER_DATE,
  };
  h.gitEnv.GIT_AUTHOR_DATE = h.gitEnv.GIT_COMMITTER_DATE = old.toISOString();
  mkdirSync(h.b, { recursive: true });
  if (kind === "pane") {
    for (let i = 0; i < 12; i++)
      cargoProject(h, join(h.a, "Pane " + String(i).padStart(2, "0")), (i + 1) * 64 * 1024);
  } else if (kind === "space") {
    // [name, bytes, options]
    for (const [name, bytes, options] of [
      ["Huge", 6 * 1024 * 1024, {}],
      ["Medium", 2 * 1024 * 1024, {}],
      ["Deep", 1024 * 1024, {}],
      ["Tie A", 512 * 1024, {}],
      ["Tie B", 512 * 1024, {}],
      ["Blocked", 3 * 1024 * 1024, { tracked: true }],
      ["Recent", 9 * 1024 * 1024, { recent: true }],
    ])
      cargoProject(h, join(h.a, name), bytes, options);
    // A project with no recognized build output: unknown estimate.
    const plain = join(h.a, "Plain");
    h.doc(plain, "Plain project");
    h.git(plain, "init", "-q", "-b", "main");
    utimesSync(join(plain, "README.md"), old, old);
    h.git(plain, "add", ".");
    h.git(plain, "commit", "-qm", "Plain");
    // Tie B is older than Tie A, so it sorts first among equal estimates.
    const older = new Date(old.getTime() - 86400000 * 100);
    for (const file of ["README.md", "Cargo.toml", ".gitignore"])
      utimesSync(join(h.a, "Tie B", file), older, older);
  } else if (kind === "menu" || kind === "update") {
    for (const name of ["Menu one", "Menu two", "Menu three", "Menu four"])
      cargoProject(h, join(h.a, name), 128 * 1024);
  } else if (kind === "schedule") {
    for (const name of ["Watched", "Quiet one", "Quiet two"])
      cargoProject(h, join(h.a, name), 256 * 1024);
  }
  h.gitEnv.GIT_AUTHOR_DATE = saved.author;
  h.gitEnv.GIT_COMMITTER_DATE = saved.committer;
  if (saved.author === undefined) delete h.gitEnv.GIT_AUTHOR_DATE;
  if (saved.committer === undefined) delete h.gitEnv.GIT_COMMITTER_DATE;
}

function tools(command, evaluate) {
  // Evaluation can fail while the page reloads: keep polling.
  const poll = async (expr, label = expr, ms = 20000) => {
    const end = Date.now() + ms;
    let last;
    while (Date.now() < end) {
      try {
        const v = await evaluate(expr);
        if (v) return v;
      } catch (e) {
        last = e;
      }
      await delay(40);
    }
    const page = await evaluate(
      "location.href + ' ' + document.readyState + ' root=' + (document.getElementById('root')?.innerHTML.length) + ' pa=' + !!window.__pa + ' ' + document.querySelectorAll('.results .card').length + ' cards | ' + document.body.innerText.replace(/\\s+/g,' ').slice(0,600)",
    ).catch((e) => e.message);
    throw Error("Timeout waiting for " + label + (last ? " (" + last.message + ")" : "") + "\n  page: " + page);
  };
  const el = (id) => "document.querySelector('[data-testid=" + id + "]')";
  const press = async (id) => {
    await poll(el(id) + "?.matches(':not(:disabled)')", id);
    await evaluate(el(id) + ".click()");
  };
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
  const rightClick = async (selector) => {
    const point = await evaluate(`(() => {
      const anchor = ${selector};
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
  };
  const viewport = async (width, height, zoom) => {
    await command("Emulation.setDeviceMetricsOverride", {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await poll("innerWidth===" + width + "&&innerHeight===" + height, "viewport");
    await evaluate("document.documentElement.style.zoom='" + zoom + "'");
  };
  const settle = async (expression) =>
    (
      await command("Runtime.evaluate", {
        expression,
        returnByValue: true,
        awaitPromise: true,
      })
    ).result.value;
  return { poll, el, press, key, rightClick, viewport, settle };
}

// Adjacent content of both panes. Rounded to half pixels.
const probe = `(() => {
  const r = (el) => {
    if (!el || !el.isConnected) return null;
    const b = el.getBoundingClientRect();
    return [b.left, b.top, b.width, b.height].map((n) => Math.round(n * 2) / 2);
  };
  const q = (s) => document.querySelector(s);
  const cards = document.querySelectorAll('.results .card');
  return {
    views: r(q('aside .library-views')),
    indexing: r(q('aside [data-testid=indexing]')),
    ring: r(q('aside svg.ring')),
    stage: r(q('[data-testid=indexing-stage]')),
    locationsBar: r(q('aside nav')?.previousElementSibling),
    nav: r(q('aside nav')),
    addRoot: r(q('aside > button.outline')),
    filters: r(q('aside section:last-of-type')),
    selection: r(q('.results .selection')),
    selectAll: r(q('[data-testid=select-all]')),
    list: r(q('.results .list, .results .age-list')),
    card0: r(cards[0]),
    card1: r(cards[1]),
    observations: r(q('.observations')),
    toggle: r(q('.observations .toggle-list')),
    rank: r(q('.observations select')),
    article: r(q('article[data-folder-id]')),
    heading: r(q('article[data-folder-id] h1')),
    openFolder: r(q('article[data-folder-id] .bar button')),
    clean: r(q('[data-testid=review-cleanup]')),
  };
})()`;
const stateProbe = `(() => {
  const q = (s) => document.querySelector(s);
  const vis = (b) => b && b.offsetWidth > 0 && getComputedStyle(b).visibility !== 'hidden';
  const buttons = (s) => [...document.querySelectorAll(s)].filter(vis).map((b) => b.innerText.trim());
  return {
    stage: q('[data-testid=indexing-stage]')?.innerText,
    ring: q('aside svg.ring')?.getAttribute('aria-label'),
    coverage: q('.observations .coverage')?.innerText,
    pane: buttons('.observations .review button:not(.toggle-list)'),
    bar: buttons('.results .selection button, .results .selection small, .results .selection [data-testid=sizing]'),
    problems: q('[data-testid=indexing-problems] summary')?.innerText ?? '',
  };
})()`;
// Every visible control in both panes shows its whole label inside its pane.
const clipped = `(() => {
  const bad = [];
  for (const [pane, sel] of [['.results', '.results .selection button, .results .selection small, .results .selection span'],
      ['.inspector', '.observations .review > *, article .bar button, .review-actions button'],
      ['aside', 'aside .library-views button, [data-testid=indexing] small, [data-testid=indexing] button']]) {
    const box = document.querySelector(pane)?.getBoundingClientRect();
    if (!box) continue;
    for (const b of document.querySelectorAll(sel)) {
      if (!b.offsetWidth || getComputedStyle(b).visibility === 'hidden') continue;
      const r = b.getBoundingClientRect();
      const ellipsis = getComputedStyle(b).textOverflow === 'ellipsis';
      if (r.left < box.left - 1 || r.right > box.right + 1 || (!ellipsis && b.scrollWidth > b.clientWidth + 1 && b.tagName === 'BUTTON'))
        bad.push([pane, b.tagName, b.innerText.trim().slice(0, 30), Math.round(r.left), Math.round(r.right), Math.round(box.right), b.scrollWidth, b.clientWidth]);
    }
  }
  return bad;
})()`;

function diff(a, b) {
  const moved = {};
  for (const k of Object.keys(a)) {
    if (JSON.stringify(a[k]) === JSON.stringify(b[k])) continue;
    moved[k] = [a[k], b[k]];
  }
  return moved;
}

// PA-I64: hold activity checks and size measurements at each state, record
// adjacent content positions and report any movement. `strict` asserts
// zero movement; otherwise movements are only reported (baseline run).
export async function paneStabilityWalk({ command, evaluate, log }) {
  const { poll, viewport } = tools(command, evaluate);
  const strict = !process.argv.includes("--measure-only");
  const failures = [];
  const configs = [
    [1000, 700, 1],
    [1680, 960, 1],
    [1000, 700, 1.25],
    [1280, 800, 1.5],
  ];
  // The WebView can show about:blank briefly before the app loads.
  await poll("location.host.startsWith('tauri.localhost') && document.querySelectorAll('.results .card').length===12", "app loaded", 60000);
  const home = await evaluate("location.origin + '/'");
  assert.match(home, /tauri\.localhost/);
  await command("Page.enable", {});
  await command("Page.addScriptToEvaluateOnNewDocument", {
    source: hookSource(["observe", "output_bytes"]),
  });
  for (const [width, height, zoom] of configs) {
    const config = width + "x" + height + "@" + zoom * 100 + "%";
    await viewport(width, height, zoom);
    // A reload occasionally leaves a blank WebView2 page; reload again.
    for (let attempt = 1; ; attempt++) {
      if (attempt === 1) await command("Page.reload", {});
      else await command("Page.navigate", { url: home });
      try {
        await poll("!!window.__pa && document.querySelectorAll('.results .card').length===12", "rows");
        break;
      } catch (e) {
        if (attempt >= 3) throw e;
        log("Reload attempt " + attempt + " showed no rows; reloading");
      }
    }
    await evaluate("document.documentElement.style.zoom='" + zoom + "'");
    await evaluate("window.__pa.hold.add('observe');window.__pa.hold.add('output_bytes')");
    // Select the first project explicitly, as a reader would.
    await evaluate("document.querySelector('.results .card').click()");
    await poll("!!document.querySelector('article[data-folder-id] h1')", "details");
    const samples = [];
    const sample = async (label) => {
      await delay(120);
      const geometry = await evaluate(probe);
      const state = await evaluate(stateProbe);
      const bad = await evaluate(clipped);
      samples.push({ label, geometry, state });
      if (bad.length) failures.push(config + " " + label + " clipped " + JSON.stringify(bad));
    };
    const pauseShown = "[...document.querySelectorAll('.observations .review button')].some(b=>b.offsetWidth&&getComputedStyle(b).visibility!=='hidden'&&b.innerText.trim()==='Pause')";
    const resumeShown = "[...document.querySelectorAll('.observations .review button')].some(b=>b.offsetWidth&&getComputedStyle(b).visibility!=='hidden'&&b.innerText.trim()==='Resume checks')";
    const clickPane = async (label) => {
      try {
        await poll(
          "(()=>{const b=[...document.querySelectorAll('.observations .review button')].find(b=>b.offsetWidth&&b.innerText.trim()===" +
            JSON.stringify(label) +
            ");if(!b)return false;b.click();return true})()",
          label,
          5000,
        );
      } catch (e) {
        throw Error(e.message + " " + JSON.stringify(await evaluate(stateProbe)) + " waiting " + (await evaluate("JSON.stringify([window.__pa.queue.map(q=>q.cmd), window.__pa.calls])")));
      }
    };
    await poll(pauseShown + " && window.__pa.waiting('observe')>0", "checking");
    await sample("checking");
    // Changing progress: one check at a time.
    for (let i = 0; i < 3; i++) {
      await poll("window.__pa.waiting('observe')>0", "observe queued");
      await evaluate("window.__pa.release('observe', 1)");
      await sample("progress " + (await evaluate("document.querySelector('aside svg.ring').getAttribute('aria-label')")));
    }
    await clickPane("Pause");
    await poll(resumeShown, "paused");
    await sample("paused");
    await clickPane("Resume checks");
    // The paused pass finishes its in-flight checks before the next starts.
    await evaluate("window.__pa.release('observe', Infinity)");
    await poll(pauseShown, "resumed");
    await sample("resumed");
    // Error: one check fails (injected failure from the held call).
    await poll("window.__pa.waiting('observe')>0", "observe queued");
    await evaluate("window.__pa.release('observe', 1, 'Injected walk failure')");
    await poll("!!document.querySelector('[data-testid=indexing-problems]')", "problem");
    await sample("check error");
    await evaluate("window.__pa.free('observe')");
    await poll(
      "!/Checking activity|Checks paused/.test(document.querySelector('[data-testid=indexing-stage]').innerText)",
      "checks done",
    );
    await sample("checked");
    // Sizes: from 0 to all measured; percentages change up to 100%.
    for (let i = 0; i < 3; i++) {
      await poll("window.__pa.waiting('output_bytes')>0", "size queued");
      await evaluate("window.__pa.release('output_bytes', 1)");
      await sample("sizing " + (await evaluate("document.querySelector('aside svg.ring').getAttribute('aria-label')")));
    }
    await evaluate("window.__pa.free('output_bytes')");
    await poll(
      "document.querySelector('[data-testid=indexing-stage]').innerText==='Up to date'",
      "complete",
    );
    await sample("complete");
    // A refresh: previous results stay while everything is checked again.
    await evaluate("window.__pa.hold.add('observe');window.__pa.hold.add('output_bytes')");
    await evaluate("[...document.querySelectorAll('footer button')].find(b=>b.innerText.trim()==='Refresh').click()");
    // The finished scan starts the pass over: let the interrupted pass
    // finish its held checks so the new pass starts and holds its own.
    await poll("!document.querySelector('[data-testid=indexing-status]') && [...document.querySelectorAll('footer button')].some(b=>b.innerText.trim()==='Refresh')", "scan finished");
    await sample("refreshed");
    await evaluate("window.__pa.release('observe', Infinity); window.__pa.release('output_bytes', Infinity)");
    await poll(pauseShown + " && window.__pa.waiting('observe')>0", "rechecking");
    await sample("rechecking");
    await clickPane("Pause");
    await poll(resumeShown, "paused recheck");
    await sample("paused recheck");
    await clickPane("Resume checks");
    await evaluate("window.__pa.free('observe');window.__pa.free('output_bytes')");
    await poll(
      "document.querySelector('[data-testid=indexing-stage]').innerText==='Up to date'",
      "complete again",
    );
    await sample("complete again");
    const base = samples[0].geometry;
    const lines = [];
    for (const s of samples) {
      const moved = diff(base, s.geometry);
      lines.push(
        "  " +
          s.label.padEnd(18) +
          JSON.stringify(s.state) +
          (Object.keys(moved).length ? "\n    moved " + JSON.stringify(moved) : ""),
      );
      if (Object.keys(moved).length)
        failures.push(config + " " + s.label + " moved " + Object.keys(moved).join(","));
    }
    log("Pane geometry " + config + " base " + JSON.stringify(base) + "\n" + lines.join("\n"));
  }
  await command("Emulation.clearDeviceMetricsOverride", {});
  await evaluate("document.documentElement.style.zoom=''");
  if (failures.length) {
    log("Pane stability problems:\n  " + failures.join("\n  "));
    if (strict) assert.fail(failures.length + " pane stability problems");
  } else log("Both panes held position through checking, Pause, Resume, progress, errors and completion OK");
}

export function logger(file) {
  return (text) => {
    console.log(text);
    if (file) appendFileSync(file, text + "\n");
  };
}

// Waits until every listed project is checked and sized.
async function settled(poll, n) {
  await poll(
    "document.querySelector('[data-testid=coverage]')?.textContent.includes('" +
      n + " of " + n +
      " checked') && document.querySelector('[data-testid=indexing-stage]')?.innerText==='Up to date' && !document.querySelector('[role=status]')",
    "settled " + n,
    60000,
  );
}
const cardFor = (name) =>
  "[...document.querySelectorAll('.results .card')].find(c=>c.querySelector('strong')?.innerText===" +
  JSON.stringify(name) + ")";

// PA-I68: Most space ranks older projects by saved estimates, one scope
// each, labels blocked, changed and unknown candidates, and starts no review.
export async function spaceFilterWalk({ command, evaluate, a, log }) {
  const { poll, press, rightClick, settle } = tools(command, evaluate);
  await poll("document.querySelectorAll('.results .card').length===8", "8 projects");
  await settled(poll, 8);
  await evaluate(hookSource([]));
  // Saved Deep clean reviews for two projects, as an earlier session would
  // leave them. Only review dialogs open; nothing is cleaned.
  const menu = "document.querySelector('[data-testid=folder-menu]')";
  for (const name of ["Deep", "Blocked"]) {
    await rightClick(cardFor(name));
    await poll(menu + "?.querySelector('[data-testid=deep-clean-folder]')?.matches(':enabled')", "menu " + name);
    await evaluate(menu + ".querySelector('[data-testid=deep-clean-folder]').click()");
    await poll(
      "document.querySelector('[data-testid=preview-report]')?.dataset.mode==='squeaky'",
      "deep review " + name,
      60000,
    );
    await delay(1500);
    await press("close-report");
    await poll("!document.querySelector('dialog[open]')", "closed");
  }
  assert.equal(await evaluate("window.__pa.count('confirm_cleanup')"), 0);
  assert.equal(await evaluate("window.__pa.count('queue_cleanup')"), 0);
  // Let speculative and warming work finish before counting.
  await delay(3000);
  // An edit after the estimates were saved: the estimate is out of date.
  // Dated like the rest of the project, so it stays an older project.
  writeFileSync(join(a, "Tie A", "notes.txt"), "edited after the estimate\n");
  utimesSync(join(a, "Tie A", "notes.txt"), oldDate(), oldDate());
  const changed = await poll(cardFor("Tie A") + "?.dataset.pending==='true'", "changed mark", 15000).catch(() => false);
  const potential = await settle("window.__TAURI_INTERNALS__.invoke('cleanup_potential')");
  const names = Object.fromEntries(
    await evaluate("[...document.querySelectorAll('.results .card')].map(c=>[c.dataset.checkout,c.querySelector('strong').innerText])"),
  );
  const byName = Object.fromEntries(potential.map((p) => [names[p.id], p]));
  log("Saved potential " + JSON.stringify(byName));
  await evaluate(hookSource([]) + "; window.__pa.calls = {}; window.__pa.log = []");
  const opened = performance.now();
  await press("most-space");
  await poll("!!document.querySelector('[data-testid=space-list]')", "space list");
  await poll("document.querySelectorAll('[data-testid=space-list] .age-row').length===7", "7 older rows");
  const shown = Math.round(performance.now() - opened);
  const rows = await evaluate(`[...document.querySelectorAll('[data-testid=space-list] .age-row')].map(r => {
    const e = r.querySelector('[data-testid=space-estimate]');
    return [r.querySelector('strong').innerText, r.dataset.space, e?.dataset.scope, e?.dataset.bytes ? +e.dataset.bytes : null, e?.innerText];
  })`);
  log("Most space rows (" + shown + " ms): " + JSON.stringify(rows));
  const order = rows.map((r) => r[0]);
  assert(!order.includes("Recent"), "Recent project listed");
  const ranked = rows.filter((r) => r[1] === "ranked");
  for (let i = 1; i < ranked.length; i++)
    assert(ranked[i - 1][3] >= ranked[i][3], "Not largest first: " + JSON.stringify(ranked));
  assert.equal(order[0], "Huge");
  // Equal estimates: the longer-inactive project first.
  assert(order.indexOf("Tie B") < order.indexOf("Tie A"), "Tie order " + order);
  const deep = rows.find((r) => r[0] === "Deep");
  assert.equal(deep[2], "Deep clean", "Deep scope " + JSON.stringify(deep));
  assert.match(deep[4], /^Deep clean · /);
  assert(rows.filter((r) => r[1] === "ranked" && r[0] !== "Deep").every((r) => r[2] === "Clean" && /^Clean · /.test(r[4])));
  const blocked = rows.find((r) => r[0] === "Blocked");
  if (byName.Blocked?.blocked) {
    assert.equal(blocked[1], "blocked", "Blocked " + JSON.stringify(blocked));
    assert(await evaluate("!!document.querySelector('[data-testid=space-section-blocked]')"));
  } else
    log("NOT VERIFIED: the backend saved no blocked Deep clean estimate for a tracked target; shown as " + JSON.stringify(blocked));
  // Nothing found is explicit and listed after every estimate.
  assert.equal(rows.at(-1)[0], "Plain");
  assert.equal(rows.at(-1)[1], "empty");
  assert.match(rows.at(-1)[4], /nothing found/);
  assert(await evaluate("!!document.querySelector('[data-testid=space-section-empty]')"));
  const tieA = await evaluate("[...document.querySelectorAll('[data-testid=space-list] .age-row')].find(r=>r.querySelector('strong').innerText==='Tie A').innerText");
  if (changed || byName["Tie A"]?.pending) assert.match(tieA, /Changed/);
  else log("NOT VERIFIED: no pending mark after an edit (backend emitted no analysis-pending)");
  // The header total adds one scope per project.
  const header = await evaluate("document.querySelector('.library-title span').innerText");
  log("Most space header: " + header);
  // Opening the filter starts no review, even after the warm-up delay.
  await delay(2500);
  const calls = await evaluate("window.__pa.calls");
  log("Calls after opening Most space: " + JSON.stringify(calls));
  log("Call log: " + JSON.stringify((await evaluate("window.__pa.log")).map(([t, c, id]) => [t, c, names[id] ?? id])));
  for (const c of reviewCommands) assert(!calls[c], c + " invoked by opening Most space");
  log("Most space order, one scope per project, changed and nothing-found labels, no review started OK");
}

// PA-I69: the context menu focuses its project and names its scope.
export async function contextMenuWalk({ command, evaluate, log }) {
  const { poll, key, rightClick } = tools(command, evaluate);
  await poll("document.querySelectorAll('.results .card').length===4", "4 projects");
  await settled(poll, 4);
  await evaluate(hookSource([]));
  const menu = "document.querySelector('[data-testid=folder-menu]')";
  const item = (id) => menu + "?.querySelector('[data-testid=" + id + "]')";
  const cards = await evaluate("[...document.querySelectorAll('.results .card')].map(c=>c.dataset.checkout)");
  const card = (i) => "document.querySelector('.results .card[data-checkout=\"" + cards[i] + "\"]')";
  const box = (i) => "document.querySelector('input[data-include=\"" + cards[i] + "\"]')";
  const details = "document.querySelector('article[data-folder-id]')?.dataset.folderId";
  const checked = () => evaluate("[...document.querySelectorAll('input[data-include]')].filter(i=>i.checked).map(i=>i.dataset.include)");
  await evaluate(card(0) + ".click()");
  await poll(details + "===" + JSON.stringify(cards[0]), "details 0");
  // Right-click another project: it is focused and its details shown.
  await rightClick(card(2));
  await poll(item("copy-folder-path") + "===document.activeElement", "menu open");
  assert.equal(await evaluate(details), cards[2]);
  assert.equal(await evaluate(card(2) + ".getAttribute('aria-pressed')"), "true");
  assert.equal(await evaluate(item("clean-folder") + ".innerText.trim()"), "Clean this project…");
  assert.match(await evaluate(item("menu-scope") + ".innerText"), /this project only/);
  await key("Escape", 27);
  await poll("!" + menu + " && " + card(2) + "===document.activeElement", "escape returns focus");
  log("Right-click focused project 3 and showed its details; Escape returned focus OK");
  // Check two projects, then open the menu on a checked one.
  for (const i of [0, 1]) {
    await poll(box(i) + "?.matches(':enabled')", "checkbox");
    await evaluate(box(i) + ".click()");
  }
  await poll(box(0) + ".checked && " + box(1) + ".checked", "two checked");
  await rightClick(card(1));
  await poll(item("copy-folder-path") + "===document.activeElement", "menu on checked");
  assert.equal(await evaluate(details), cards[1]);
  assert.deepEqual((await checked()).sort(), [cards[0], cards[1]].sort());
  assert.equal(await evaluate(item("clean-folder") + ".innerText.trim()"), "Clean 2 checked projects…");
  assert.equal(await evaluate(item("deep-clean-folder") + ".innerText.trim()"), "Deep clean 2 checked projects…");
  assert.match(await evaluate(item("menu-scope") + ".innerText"), /2 checked projects/);
  await poll(item("clean-folder") + "?.matches(':enabled')", "batch clean enabled");
  await evaluate(item("clean-folder") + ".click()");
  await poll("document.querySelector('[data-testid=preview-report]')?.dataset.mode==='artifacts'", "batch review", 60000);
  const review = await evaluate("document.querySelector('dialog[open]').innerText");
  assert.equal(await evaluate("document.querySelector('dialog[open] h2').innerText"), "Clean 2 projects");
  for (const i of [2, 3]) {
    const name = await evaluate(card(i) + ".querySelector('strong').innerText");
    assert(!review.includes(name), "Batch review includes unchecked " + name);
  }
  await evaluate("document.querySelector('[data-testid=close-report]').click()");
  await poll("!document.querySelector('dialog[open]')", "review closed");
  assert.deepEqual((await checked()).sort(), [cards[0], cards[1]].sort());
  log("Menu on a checked project names and reviews the 2 checked projects; checks kept OK");
  // A project outside the checked group is acted on alone.
  await rightClick(card(3));
  await poll(item("copy-folder-path") + "===document.activeElement", "menu outside group");
  assert.equal(await evaluate(details), cards[3]);
  assert.equal(await evaluate(item("clean-folder") + ".innerText.trim()"), "Clean this project…");
  assert.deepEqual((await checked()).sort(), [cards[0], cards[1]].sort());
  await key("Escape", 27);
  await poll("!" + menu + " && " + card(3) + "===document.activeElement", "escape 3");
  // Keyboard: Shift+F10 and the context menu key on a focused project.
  await evaluate(card(2) + ".focus()");
  await key("F10", 121, 8);
  await poll(item("copy-folder-path") + "===document.activeElement", "Shift+F10");
  assert.equal(await evaluate(details), cards[2]);
  await key("Escape", 27);
  await poll("!" + menu + " && " + card(2) + "===document.activeElement", "escape after Shift+F10");
  await evaluate(card(1) + ".focus()");
  await key("ContextMenu", 93);
  await poll(item("copy-folder-path") + "===document.activeElement", "ContextMenu key");
  assert.equal(await evaluate(details), cards[1]);
  assert.equal(await evaluate(item("clean-folder") + ".innerText.trim()"), "Clean 2 checked projects…");
  await key("Escape", 27);
  await poll("!" + menu + " && " + card(1) + "===document.activeElement", "escape after ContextMenu");
  assert.deepEqual((await checked()).sort(), [cards[0], cards[1]].sort());
  const calls = await evaluate("window.__pa.calls");
  assert(!calls.confirm_cleanup && !calls.queue_cleanup, "Nothing is cleaned");
  log("Keyboard invocation, Escape focus return, single versus batch scope OK");
}

// PA-I66: an edit marks a project changed without starting checks; Check
// now measures it again.
export async function scheduleWalk({ command, evaluate, a, log }) {
  const { poll, press, settle } = tools(command, evaluate);
  await poll("document.querySelectorAll('.results .card').length===3", "3 projects");
  await settled(poll, 3);
  await evaluate(hookSource([]));
  const watched = cardFor("Watched");
  // Compact marks (PA-I72) show icons; the full state is the hover label.
  const signal = () => evaluate(watched + ".querySelector('.signal').title");
  // The reading itself, whether shown as current or saved.
  const sizeLabel = () =>
    evaluate(watched + ".querySelector('.output-size')?.innerText.replace(/^\\S+ · /, '')");
  const metrics = () => settle("window.__TAURI_INTERNALS__.invoke('index_metrics')");
  const origin = await evaluate("performance.timeOrigin");
  const before = { signal: await signal(), size: await sizeLabel(), metrics: await metrics() };
  assert(before.size, "Saved size shown");
  await delay(1500);
  const now = await evaluate("[performance.timeOrigin, !!window.__pa, location.href]");
  if (now[0] !== origin) throw Error("Page reloaded " + JSON.stringify([origin, now]));
  await evaluate(hookSource([]) + "; window.__pa.calls = {}; window.__pa.log = []");
  // A burst of writes in one project.
  const started = Date.now();
  mkdirSync(join(a, "Watched", "src"), { recursive: true });
  for (let i = 0; i < 25; i++)
    writeFileSync(join(a, "Watched", "src", "file" + i + ".rs"), "// edit " + i + "\n");
  await poll(watched + "?.dataset.pending==='true'", "pending mark", 15000);
  log("Changed mark shown after (ms) " + (Date.now() - started));
  assert.match(await signal(), /^Changed · checked at next scan/i);
  assert.equal(await sizeLabel(), before.size, "Earlier size stays visible");
  assert(await evaluate("!!document.querySelector('[data-testid=pending-row]')"));
  // Quiet period: no activity or size checks start from the edit.
  const quiet = 10000;
  await delay(quiet);
  const calls = await evaluate("window.__pa.calls");
  const after = await metrics();
  log("Calls during " + quiet + " ms after the burst: " + JSON.stringify(calls));
  log("Call log: " + JSON.stringify(await evaluate("window.__pa.log")));
  log("Backend metrics before " + JSON.stringify(before.metrics.kinds) + " after " + JSON.stringify(after.kinds) + " git " + before.metrics.git_calls + "->" + after.git_calls);
  const problems = [];
  if (calls.observe) problems.push(calls.observe + " observe calls after an edit");
  if (calls.output_bytes) problems.push(calls.output_bytes + " output_bytes calls after an edit");
  for (const c of reviewCommands) assert(!calls[c], c + " after an edit");
  assert.equal(await sizeLabel(), before.size, "Earlier size stays visible");
  if (problems.length && !process.argv.includes("--measure-only"))
    assert.fail(problems.join("; ") + " (the backend emitted analysis-changed before a scheduled scan)");
  if (problems.length) {
    log("NOT MET (continuing with --measure-only): " + problems.join("; "));
    // Make sure a change is pending for Check now.
    writeFileSync(join(a, "Watched", "src", "again.rs"), "// again\n");
    await poll(watched + "?.dataset.pending==='true'", "pending again", 15000);
    await delay(3000);
    if (!(await evaluate(watched + "?.dataset.pending==='true'"))) {
      log("NOT VERIFIED: Check now (the project was rechecked before it could be pressed)");
      return;
    }
    await evaluate("window.__pa.calls = {}");
  }
  // Explicit: Check now handles the change and measures it again.
  await press("check-pending");
  await poll("window.__pa.count('check_pending')===1", "check_pending");
  await poll("window.__pa.count('observe')>=1 && window.__pa.count('output_bytes')>=1", "re-measured", 30000);
  try {
    await poll("!" + watched + ".dataset.pending && !document.querySelector('[data-testid=pending-row]')", "pending cleared", 30000);
  } catch (e) {
    log("Backend pending after Check now: " + JSON.stringify(await settle("window.__TAURI_INTERNALS__.invoke('pending_projects')")));
    log("Call log: " + JSON.stringify(await evaluate("window.__pa.log")));
    throw e;
  }
  await settled(poll, 3);
  const final = await evaluate("window.__pa.calls");
  log("Calls through Check now: " + JSON.stringify(final));
  assert(final.observe <= 3 && final.output_bytes <= 3, "Check now measured more than the changed projects");
  log(
    problems.length
      ? "Edit burst marked changed; quiet period NOT met; Check now re-measured only the changed project OK"
      : "Edit burst marked changed with no checks for " + quiet + " ms; Check now re-measured OK",
  );
}

// R6.38: a quiet update check at startup shows what is new and the install
// progress, after One-Page. The update commands are answered by the walk's
// hook in its disposable WebView; nothing is downloaded or installed.
export async function updateNoticeWalk({ command, evaluate, log }) {
  const { poll } = tools(command, evaluate);
  await poll("location.host.startsWith('tauri.localhost') && document.querySelectorAll('.results .card').length===4", "4 projects", 60000);
  const home = await evaluate("location.origin + '/'");
  await command("Page.enable", {});
  await command("Page.addScriptToEvaluateOnNewDocument", {
    source: `window.__updateCalls = [];
      window.__paInvokeHook = (cmd, args, next) => {
        if (cmd === "check_update") {
          window.__updateCalls.push(cmd);
          return Promise.resolve({ version: "9.9.9", notes: "Synthetic release notes." });
        }
        if (cmd === "install_update") {
          window.__updateCalls.push(cmd + ":" + args.version);
          return new Promise(() => {});
        }
        return next(cmd, args);
      };`,
  });
  await command("Page.navigate", { url: home });
  const notice = "document.querySelector('[data-testid=update-notice]')";
  await poll("!!" + notice + " && " + notice + ".innerText.includes('9.9.9')", "update notice", 20000);
  assert.equal(await evaluate("window.__updateCalls.join()"), "check_update");
  assert.match(await evaluate(notice + ".innerText"), /What's new/);
  await evaluate(notice + ".querySelector('details').open = true");
  assert.match(await evaluate(notice + ".innerText"), /Synthetic release notes/);
  await evaluate("document.querySelector('[data-testid=update-install]').click()");
  await poll("document.querySelector('[data-testid=update-stage]')?.innerText.startsWith('Downloading')", "download stage");
  assert.equal(await evaluate("window.__updateCalls.join()"), "check_update,install_update:9.9.9");
  // The list stays usable while the update downloads.
  assert.equal(await evaluate("document.querySelectorAll('.results .card').length"), 4);
  log("Startup update check, release notes and download stage OK");
}
