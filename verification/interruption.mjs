import { baselineHashes } from "./retained.mjs";
import { version as current } from "./version.mjs";
// Windows only. Crash fixtures exit inside the real NSIS swap, bypassing rollback.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync,
  rmSync, writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

assert.equal(process.platform, "win32");
const packages = fileURLToPath(new URL("../target/packages/", import.meta.url));
const script = fileURLToPath(new URL("../packaging/windows.nsi", import.meta.url));
const faultDir = fileURLToPath(new URL("../target/fault-fixtures/", import.meta.url));
mkdirSync(faultDir, { recursive: true });
const cached = join(process.env.LOCALAPPDATA, "tauri", "NSIS", "makensis.exe");
const compiler = existsSync(cached) ? cached : "makensis.exe";
const old = "0.2.0";
const setup = v => join(packages, "Projectarium-" + v + "-x64-setup.exe");
const sha = file => createHash("sha256").update(readFileSync(file)).digest("hex");
const binaries = ["projectarium.exe", "projectarium-desktop.exe"];
const members = [...binaries, "Uninstall.exe", "version.txt", ".projectarium-install"];
const staging = ".projectarium-setup";
for (const version of [old, current]) {
  const file = setup(version);
  assert(lstatSync(file).isFile());
  if (version === old) assert.equal(sha(file), baselineHashes.setup);
  assert.equal(sha(file), readFileSync(file + ".sha256", "ascii").trim().split(/\s+/)[0]);
}

const base = resolve(tmpdir());
const fixture = mkdtempSync(join(base, "pa-interruption-"));
const state = join(fixture, "Catalog");
const env = {
  ...process.env,
  TEMP: fixture, TMP: fixture,
  LOCALAPPDATA: join(fixture, "Local"), APPDATA: join(fixture, "Roaming"),
  PROJECTARIUM_HOME: state,
};

function snapshot(directory) {
  assert(lstatSync(directory).isDirectory());
  return Object.fromEntries(readdirSync(directory).map(name => {
    const file = join(directory, name);
    const stat = lstatSync(file);
    assert(stat.isFile() || stat.isDirectory());
    return [name, stat.isFile() ? sha(file) : snapshot(file)];
  }));
}

function checkInstall(directory, version) {
  const files = snapshot(directory);
  assert.deepEqual(Object.keys(files).sort(), [...members].sort());
  for (const name of binaries) assert.equal(files[name], version === old ? baselineHashes[name] : sha(join(packages, version, name)));
  assert.equal(readFileSync(join(directory, "version.txt"), "ascii"), version);
  return files;
}

function build(phase) {
  const out = join(phase === "publish" ? faultDir : fixture, "interrupt-" + phase + ".exe");
  execFileSync(compiler, [
    "/V2", "/DVERSION=" + current, "/DPA_TEST_INTERRUPT=" + phase,
    "/DBIN=" + join(packages, current), "/DOUTPUT=" + out, script,
  ], { cwd: fixture, env, windowsHide: true, stdio: "inherit" });
  if (phase === "publish") {
    writeFileSync(out + ".sha256", sha(out) + "  " + basename(out) + "\n", "ascii");
  }
  return out;
}

function checkCut(directory, phase, original) {
  const partial = snapshot(directory);
  const stage = partial[staging];
  const moved = phase === "backup" ? 1 : members.length;
  const published = { backup: 0, publish: 1, cleanup: members.length }[phase];
  const remaining = [...members.slice(moved), ...members.slice(0, published), staging];
  assert.deepEqual(Object.keys(partial).sort(), remaining.sort());
  const staged = [...members.slice(0, moved).map(n => "old-" + n), ...members.slice(published)];
  assert.deepEqual(Object.keys(stage).sort(), staged.sort());
  for (const [i, name] of members.entries()) {
    assert.equal(i < moved ? stage["old-" + name] : partial[name], original[name]);
    const fresh = join(i < published ? directory : join(directory, staging), name);
    assert(lstatSync(fresh).isFile());
    if (binaries.includes(name)) assert.equal(sha(fresh), sha(join(packages, current, name)));
    if (name === "version.txt") assert.equal(readFileSync(fresh, "ascii"), current);
  }
  return partial;
}

try {
  mkdirSync(env.LOCALAPPDATA);
  mkdirSync(env.APPDATA);
  mkdirSync(join(state, "Archives"), { recursive: true });
  for (const name of ["catalog.sqlite", "roots.json", "Archives/saved.zip"]) {
    writeFileSync(join(state, name), "synthetic sentinel " + name);
  }
  const catalog = snapshot(state);
  function run(exe, destination, status, uninstall = false) {
    // NSIS consumes the destination raw, last and unquoted, including spaces.
    const result = spawnSync(exe, ["/S", "/NOSHORTCUT", (uninstall ? "_?=" : "/D=") + destination], {
      cwd: fixture, env, argv0: '"' + exe + '"', windowsVerbatimArguments: true,
      windowsHide: true, timeout: 120_000, stdio: "ignore",
    });
    if (result.error) throw result.error;
    assert.equal(result.status, status, basename(exe));
    assert.deepEqual(snapshot(state), catalog, "Catalog sentinel changed");
  }

  const baseline = join(fixture, "Ordinary upgrade");
  run(setup(old), baseline, 0);
  checkInstall(baseline, old);
  run(setup(current), baseline, 0);
  checkInstall(baseline, current);
  const uninstall = join(fixture, "Uninstall.exe");
  copyFileSync(join(baseline, "Uninstall.exe"), uninstall);
  for (const phase of ["publish", "backup", "cleanup"]) {
    const dir = join(fixture, "Interrupted café " + phase);
    const fresh = join(fixture, "Recovered " + phase);
    const interrupted = build(phase);
    run(setup(old), dir, 0);
    const original = checkInstall(dir, old);
    run(interrupted, dir, 73);
    const partial = checkCut(dir, phase, original);
    run(setup(current), dir, 2);
    assert.deepEqual(snapshot(dir), partial);
    run(uninstall, dir, 2, true);
    assert.deepEqual(snapshot(dir), partial);
    run(setup(current), fresh, 0);
    checkInstall(fresh, current);
    assert.deepEqual(snapshot(dir), partial);
    console.log(phase + ": exit 73, repair/uninstall refused, fresh install verified, partial and catalog hashes unchanged");
  }
} finally {
  assert.equal(resolve(fixture, ".."), base);
  assert(lstatSync(fixture).isDirectory());
  rmSync(fixture, { recursive: true, maxRetries: 10, retryDelay: 300 });
}
