#!/usr/bin/env node
// One version, two files: Cargo.toml ([workspace.package], inherited by every
// crate) and desktop/tauri.conf.json (the desktop's product version and the
// installer's name).
//
//   just bump 0.4.0 | patch | minor | major [--tag]
//   just check-version 0.4.0      (a leading v is accepted)
//
// --tag commits the version files and creates an annotated tag. It never
// pushes: pushing the tag starts the release workflow.
import { readFileSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const files = [
  ["Cargo.toml", /(\[workspace\.package\][^[]*?\nversion\s*=\s*)"([^"]+)"/],
  ["desktop/tauri.conf.json", /("version"\s*:\s*)"([^"]+)"/],
];
// The installer and Windows version resources need three plain numbers.
const plain = /^(\d+)\.(\d+)\.(\d+)$/;

const read = ([path, pattern]) => {
  const found = pattern.exec(readFileSync(root + path, "utf8"));
  if (!found) throw Error(`No version found in ${path}`);
  return found[2];
};
const run = (command, args) => {
  const result = spawnSync(command, args, { cwd: root, stdio: "inherit" });
  if (result.status !== 0) throw Error(`${command} ${args.join(" ")} failed`);
};

function check(wanted) {
  if (!plain.test(wanted)) throw Error("Usage: just check-version <x.y.z>");
  const wrong = files.filter((f) => read(f) !== wanted);
  for (const f of files) console.log(`${f[0]}: ${read(f)}`);
  if (wrong.length) throw Error(`Expected ${wanted} in every file. Run: just bump ${wanted}`);
  const notes = readFileSync(root + "CHANGELOG.md", "utf8");
  if (!notes.includes(`\n## ${wanted}`)) throw Error(`CHANGELOG.md has no "## ${wanted}" section`);
}

function bump(request, tag) {
  const current = read(files[0]);
  const [major, minor, patch] = plain.exec(current).slice(1).map(Number);
  const next =
    { major: `${major + 1}.0.0`, minor: `${major}.${minor + 1}.0`, patch: `${major}.${minor}.${patch + 1}` }[request] ??
    request.replace(/^v/, "");
  if (!plain.test(next)) throw Error("Usage: just bump <x.y.z | patch | minor | major> [--tag]");
  if (tag) {
    const status = spawnSync("git", ["status", "--porcelain"], { cwd: root, encoding: "utf8" });
    if (status.status !== 0 || status.stdout.trim()) throw Error("Commit or set aside other changes before --tag.");
  }
  for (const [path, pattern] of files) {
    const text = readFileSync(root + path, "utf8");
    writeFileSync(root + path, text.replace(pattern, `$1"${next}"`));
  }
  run("cargo", ["update", "--workspace", "--offline"]);
  if (tag) {
    check(next);
    run("git", ["add", ...files.map((f) => f[0]), "Cargo.lock"]);
    run("git", ["commit", "-m", `Release ${next}`]);
    run("git", ["tag", "-a", `v${next}`, "-m", `Projectarium ${next}`]);
    console.log(`Tagged v${next}. Nothing is pushed. To start the release:\n  git push\n  git push origin v${next}`);
  } else console.log(`${current} -> ${next}. Add a "## ${next}" section to CHANGELOG.md, then commit.`);
}

try {
  const [first, ...rest] = process.argv.slice(2);
  if (first === "--check") check((rest[0] ?? "").replace(/^v/, ""));
  else bump(first ?? "", rest.includes("--tag"));
} catch (e) {
  console.error(e.message);
  process.exit(1);
}
