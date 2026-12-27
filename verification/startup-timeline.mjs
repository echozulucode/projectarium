// Read-only startup timeline on a copy of the owner's catalog (PA-I77).
// Copies catalog.sqlite, roots.json and origin.key into a throwaway
// PROJECTARIUM_HOME, starts the desktop from PA_FIXTURE_BIN and samples what
// the window shows every 250 ms: cards, status line and check coverage.
// Inventory is read-only; nothing in the owner's projects is changed. The
// output names no projects. Usage:
//   PA_FIXTURE_BIN=target/pa81/debug node verification/startup-timeline.mjs [seconds]
import { spawn } from "node:child_process";
import { copyFileSync, mkdtempSync, mkdirSync, rmSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { createServer } from "node:net";
import { setTimeout as delay } from "node:timers/promises";

const seconds = +(process.argv[2] || 120);
const source = join(process.env.LOCALAPPDATA, "com.echozed.projectarium");
const dir = mkdtempSync(join(process.env.USERPROFILE, "pa-start-"));
const home = join(dir, "state");
mkdirSync(home);
for (const name of ["catalog.sqlite", "roots.json", "origin.key"])
  if (existsSync(join(source, name))) copyFileSync(join(source, name), join(home, name));
const server = createServer();
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const port = server.address().port;
await new Promise((ok) => server.close(ok));
const env = {
  ...process.env,
  PROJECTARIUM_HOME: home,
  WEBVIEW2_USER_DATA_FOLDER: join(dir, "view"),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=" + port,
};
const bin = resolve(process.env.PA_FIXTURE_BIN || "target/pa81/debug", "projectarium-desktop");
const start = performance.now();
const child = spawn(bin, [], { env, windowsHide: true });
const t = () => ((performance.now() - start) / 1000).toFixed(2).padStart(7);
let tab;
while (!tab) {
  if (performance.now() - start > 60000) throw Error("No window");
  const pages = await fetch("http://127.0.0.1:" + port + "/json/list")
    .then((r) => r.json())
    .catch(() => []);
  tab = pages.find((p) => p.type === "page" && p.url.includes("tauri.localhost"));
  if (!tab) await delay(100);
}
console.log(t(), "window");
const socket = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((ok, fail) => ((socket.onopen = ok), (socket.onerror = fail)));
let seq = 0;
const evaluate = (expression) =>
  new Promise((ok) => {
    const id = ++seq;
    socket.onmessage = ({ data }) => {
      const reply = JSON.parse(data);
      if (reply.id === id) ok(reply.result?.result?.value);
    };
    socket.send(
      JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, returnByValue: true } }),
    );
  });
// Hook once the app's own document has rendered; earlier calls are missed.
while (!(await evaluate("!!window.__TAURI_INTERNALS__?.invoke && document.querySelectorAll('#root *').length > 5")))
  await delay(20);
console.log(t(), "hooked");
// Record every command the window sends from here on through the app's
// `window.__paInvokeHook` seam (ui/ipc.ts): name, start, end.
await evaluate(`(() => {
  window.__calls = [];
  window.__paInvokeHook = (cmd, args, next) => {
    const call = { cmd, start: performance.now(), end: null, ok: null };
    window.__calls.push(call);
    return next(cmd, args).then(
      (v) => ((call.end = performance.now()), (call.ok = true), cmd === 'catch_up' && (window.__catchUp = v), v),
      (e) => ((call.end = performance.now()), (call.ok = false), Promise.reject(e)),
    );
  };
})()`);
const origin = (await evaluate("performance.now()")) - (performance.now() - start);
// Counts and status words only; digits are kept, names are not printed.
const probe = `(() => {
  const text = (s) => [...document.querySelectorAll(s)].map(e => e.textContent.trim()).join(' | ');
  return JSON.stringify({
    cards: document.querySelectorAll('.card').length,
    status: text('[role=status]').replace(/[A-Za-z]:\\\\[^ |]*/g, '<path>').slice(0, 140),
    coverage: text('.coverage').slice(0, 80),
    nav: text('nav button small').slice(0, 80),
  });
})()`;
let last = "";
while (performance.now() - start < seconds * 1000) {
  const now = (await evaluate(probe)) || "";
  if (now !== last) console.log(t(), now);
  last = now;
  await delay(250);
}
const calls = JSON.parse(await evaluate("JSON.stringify(window.__calls)"));
const groups = {};
for (const c of calls) {
  const g = (groups[c.cmd] ??= { n: 0, total: 0, max: 0, first: Infinity, last: 0, open: 0 });
  g.n++;
  if (c.end === null) g.open++;
  const d = (c.end ?? performance.now()) - c.start;
  g.total += d;
  g.max = Math.max(g.max, d);
  g.first = Math.min(g.first, c.start);
  g.last = Math.max(g.last, c.end ?? c.start);
}
console.log("command  calls  total s  max s  first s  last s  open");
for (const [cmd, g] of Object.entries(groups).sort((a, b) => b[1].total - a[1].total))
  console.log(
    cmd.padEnd(22),
    String(g.n).padStart(5),
    (g.total / 1000).toFixed(1).padStart(8),
    (g.max / 1000).toFixed(1).padStart(6),
    ((g.first - origin) / 1000).toFixed(1).padStart(7),
    ((g.last - origin) / 1000).toFixed(1).padStart(7),
    String(g.open).padStart(5),
  );
// Long calls, by start time.
for (const c of calls.filter((c) => (c.end ?? performance.now()) - c.start > 3000))
  console.log(
    "long",
    c.cmd,
    ((c.start - origin) / 1000).toFixed(1),
    "->",
    c.end === null ? "open" : ((c.end - origin) / 1000).toFixed(1),
  );
// Counts and timings only: the catch-up report without paths or names.
console.log(
  "catch_up",
  await evaluate(`JSON.stringify(window.__catchUp, (k, v) =>
    typeof v === 'string' && /[\\\\/]/.test(v) ? '<path>' : Array.isArray(v) ? v.length : v)`),
);
child.kill();
await delay(1500);
rmSync(dir, { recursive: true, force: true });
