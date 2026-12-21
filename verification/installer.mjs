// Offline Windows installer rehearsal. The only executable inputs are the two
// fixed release artifacts, their own uninstaller and a file-handle test helper.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import {
  copyFileSync, lstatSync, mkdirSync, mkdtempSync, readFileSync,
  readdirSync, renameSync, rmSync, symlinkSync, writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { version as newVersion } from "./version.mjs";

assert.equal(process.platform, "win32", "The installer gate requires Windows");
const packages = fileURLToPath(new URL("../target/packages/", import.meta.url));
const oldVersion = "0.1.0";
const binaries = ["projectarium.exe", "projectarium-desktop.exe"];
const setup = (v) => join(packages, "Projectarium-" + v + "-x64-setup.exe");
const sha = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");
const payloads = new Map();
for (const v of [oldVersion, newVersion]) {
  for (const file of [setup(v), ...binaries.map((name) => join(packages, v, name))]) {
    assert(lstatSync(file).isFile(), "Missing regular release artifact");
  }
  assert.equal(readFileSync(setup(v) + ".sha256", "ascii").trim().split(/\s+/)[0],
    sha(setup(v)), "Setup checksum must match its build output");
  payloads.set(v, binaries.map((name) => sha(join(packages, v, name))));
}
assert.notEqual(payloads.get(oldVersion)[1], payloads.get(newVersion)[1],
  "The upgrade must install a different desktop binary");

const base = resolve(tmpdir());
const fixture = mkdtempSync(join(base, "pa-installer-"));
const install = join(fixture, "Projectarium café");
const unrelated = join(fixture, "Unrelated files");
const state = join(fixture, "Catalog");
const scratch = join(fixture, "Temp");
const env = {
  ...process.env,
  TMP: scratch,
  TEMP: scratch,
  APPDATA: join(scratch, "Roaming"),
  LOCALAPPDATA: join(scratch, "Local"),
  PSModuleAnalysisCachePath: join(scratch, "ps-cache"),
  PROJECTARIUM_HOME: state,
  WEBVIEW2_USER_DATA_FOLDER: join(fixture, "WebView"),
};

function snapshot(dir) {
  assert(lstatSync(dir).isDirectory(), "Expected a fixture directory");
  return readdirSync(dir).sort().map((name) => {
    const file = join(dir, name);
    const stat = lstatSync(file);
    assert(stat.isFile() || stat.isDirectory(), "Unexpected link or special file");
    return [name, stat.isDirectory() ? snapshot(file) : sha(file)];
  });
}

function run(exe, args, success, label, shortcuts = false) {
  // NSIS consumes the rest of the command line as its destination. Quote only
  // argv[0], keep /D= and _?= raw and last. No command shell or user arguments.
  const result = spawnSync(exe, ["/S", ...(shortcuts ? [] : ["/NOSHORTCUT"]), args], {
    cwd: fixture,
    env,
    argv0: '"' + exe + '"',
    windowsVerbatimArguments: true,
    windowsHide: true,
    timeout: 120_000,
    stdio: "ignore",
  });
  if (result.error) throw result.error;
  assert.equal(result.signal, null, label + " terminated unexpectedly");
  assert.equal(result.status, success ? 0 : 2, label + " exit code");
  console.log(label + " passed (exit " + result.status + ")");
}

function installed(v) {
  assert.equal(readFileSync(join(install, "version.txt"), "utf8").trim(), v);
  assert(lstatSync(join(install, ".projectarium-install")).isFile());
  assert(lstatSync(join(install, "Uninstall.exe")).isFile());
  assert.deepEqual(binaries.map((name) => sha(join(install, name))), payloads.get(v),
    "Installed executables must match the versioned build");
}

async function locked(file, action) {
  // Share reads but forbid replacement. No application is launched and no
  // existing process is touched. Closing stdin releases the handle.
  const helper = join(process.env.SystemRoot, "System32", "WindowsPowerShell",
    "v1.0", "powershell.exe");
  const holder = spawn(helper, ["-NoProfile", "-NonInteractive", "-Command", [
    "$ErrorActionPreference = 'Stop'",
    "$f = [IO.File]::Open($env:PA_LOCK, 'Open', 'Read', 'Read')",
    "try { [Console]::WriteLine('ready'); [void][Console]::ReadLine() } finally { $f.Dispose() }",
  ].join("\n")], {
    cwd: fixture, env: { ...env, PA_LOCK: file },
    windowsHide: true, stdio: ["pipe", "pipe", "inherit"],
  });
  const done = once(holder, "close");
  const timer = setTimeout(() => holder.kill(), 15_000);
  try {
    const [line] = await Promise.race([once(holder.stdout, "data"), done]);
    assert.equal(String(line).trim(), "ready", "Lock helper failed to acquire file");
    clearTimeout(timer);
    action();
  } finally {
    clearTimeout(timer);
    holder.stdin.end();
    const [status] = await done;
    assert.equal(status, 0, "The fixture lock must close normally");
  }
}

// The Start menu shortcut and the Installed apps entry. These are the real
// ones of this Windows user, so skip when Projectarium is installed here.
function shortcuts() {
  const ps = (script) => {
    const r = spawnSync("pwsh", ["-NoProfile", "-NonInteractive", "-Command", script],
      { encoding: "utf8", windowsHide: true });
    assert.equal(r.status, 0, r.stderr);
    return r.stdout.trim();
  };
  const entry = () => JSON.parse(ps(`
    $k = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Projectarium'
    $l = Join-Path ([Environment]::GetFolderPath('Programs')) 'Projectarium.lnk'
    $p = Get-ItemProperty -LiteralPath $k -ErrorAction Ignore
    $target = if (Test-Path -LiteralPath $l) { (New-Object -ComObject WScript.Shell).CreateShortcut($l).TargetPath }
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new()
    @{ location = $p.InstallLocation; version = $p.DisplayVersion; uninstall = $p.UninstallString; target = $target } | ConvertTo-Json -Compress`));
  const none = { location: null, version: null, uninstall: null, target: null };
  const before = entry();
  if (before.location || before.target) {
    console.log("Skipped the shortcut check: Projectarium is installed for this user.");
    return;
  }
  const first = join(fixture, "First copy"), second = join(fixture, "Second copy");
  const uninstall = (dir) => {
    const copy = join(scratch, "Uninstall-copy.exe");
    copyFileSync(join(dir, "Uninstall.exe"), copy);
    run(copy, "_?=" + dir, true, "Uninstall " + dir.split("\\").at(-1));
  };
  try {
    run(setup(oldVersion), "/D=" + first, true, "Install with shortcuts", true);
    run(setup(newVersion), "/D=" + first, true, "Upgrade with shortcuts", true);
    const added = {
      location: first, version: newVersion,
      uninstall: '"' + join(first, "Uninstall.exe") + '"',
      target: join(first, "projectarium-desktop.exe"),
    };
    assert.deepEqual(entry(), added);
    run(setup(newVersion), "/D=" + second, true, "Second copy without shortcuts");
    uninstall(second);
    assert.deepEqual(entry(), added, "Another copy's shortcut and entry must stay");
  } finally {
    if (readdirSync(fixture).includes("First copy")) uninstall(first);
  }
  assert.deepEqual(entry(), none, "Uninstall leaves no shortcut or entry");
}

try {
  mkdirSync(scratch);
  mkdirSync(env.APPDATA);
  mkdirSync(env.LOCALAPPDATA);
  mkdirSync(unrelated);
  mkdirSync(join(state, "Archives"), { recursive: true });
  for (const path of ["catalog.sqlite", "roots.json", "Archives/saved.zip"]) {
    writeFileSync(join(state, path), "independent synthetic sentinel " + path);
  }
  for (const path of ["other.txt", ...binaries, "version.txt"]) {
    writeFileSync(join(unrelated, path), "unrelated synthetic content " + path);
  }
  const catalog = snapshot(state);
  const original = snapshot(unrelated);
  const preserved = () => {
    assert.deepEqual(snapshot(state), catalog, "Independent catalog changed");
    assert.deepEqual(snapshot(unrelated), original, "Unrelated directory changed");
  };
  run(setup(oldVersion), "/D=" + unrelated, false, "Reject unrelated directory");
  preserved();
  const link = join(fixture, "Linked");
  symlinkSync(unrelated, link, "junction");
  run(setup(oldVersion), "/D=" + join(link, "App"), false, "Refuse junction ancestor");
  preserved();
  run(setup(oldVersion), "/D=" + install, true, "Clean install");
  installed(oldVersion);
  preserved();

  const before = snapshot(install);
  const cli = join(install, binaries[0]);
  writeFileSync(cli, "unrelated replacement");
  const replaced = snapshot(install);
  run(setup(newVersion), "/D=" + install, false, "Refuse replaced executable");
  assert.deepEqual(snapshot(install), replaced);
  copyFileSync(join(packages, oldVersion, binaries[0]), cli);
  assert.deepEqual(snapshot(install), before);
  for (const name of binaries) {
    await locked(join(install, name), () => {
      run(setup(newVersion), "/D=" + install, false, "Refuse upgrade with locked " + name);
      assert.deepEqual(snapshot(install), before, "Locked upgrade changed installed files");
      preserved();
    });
  }
  const unknown = join(install, "personal.txt");
  writeFileSync(unknown, "keep this file");
  const mixed = snapshot(install);
  run(setup(newVersion), "/D=" + install, false, "Refuse upgrade with unknown files");
  assert.deepEqual(snapshot(install), mixed);
  preserved();
  renameSync(unknown, join(fixture, "personal.txt"));

  run(setup(newVersion), "/D=" + install, true, "Upgrade");
  installed(newVersion);
  preserved();
  const upgraded = snapshot(install);
  run(setup(oldVersion), "/D=" + install, false, "Refuse downgrade");
  assert.deepEqual(snapshot(install), upgraded);
  preserved();

  // Execute a fixture copy to use synchronous NSIS _?= mode. This also
  // permits checking that the installed uninstaller is actually removed.
  const remove = join(scratch, "Uninstall.exe");
  copyFileSync(join(install, "Uninstall.exe"), remove);
  run(remove, "_?=" + unrelated, false, "Reject unrelated uninstall target");
  preserved();
  assert.deepEqual(snapshot(install), upgraded);
  renameSync(join(fixture, "personal.txt"), unknown);
  const expected = [["personal.txt", sha(unknown)]];
  run(remove, "_?=" + install, true, "Uninstall program files");
  assert.deepEqual(snapshot(install), expected, "Only the unrelated file should remain");
  preserved();
  assert.equal(readFileSync(unknown, "utf8"), "keep this file");
  shortcuts();
  console.log("Both versioned payloads matched. Catalog and unrelated hashes unchanged.");
} finally {
  // The only cleanup target is the newly allocated, private test directory.
  assert.equal(resolve(fixture, ".."), base);
  assert(lstatSync(fixture).isDirectory());
  rmSync(fixture, { recursive: true, maxRetries: 10, retryDelay: 300 });
}
