// Traceability between Gherkin scenarios and tests. Read-only; touches no project.
//
// A test names the scenario it proves with a marker comment just above it:
//
//   // scenario: archive.feature: Secrets stay out of the archive
//   #[test]
//   fn secret_files_stay_out_of_the_archive() { ... }
//
// The same marker works in verification/*.mjs and *.ps1 above a named walk function or step.
// One test may carry several markers; one scenario may be proved by several tests.
//
// node verification/trace.mjs            summary, untraced scenarios, broken markers
// node verification/trace.mjs --suggest  also propose likely tests for untraced scenarios
// node verification/trace.mjs --json     machine-readable matrix
// node verification/trace.mjs --strict   fail on untraced scenarios too (not @wip, @manual, @legacy)
//
// Exit 1 when a marker names a scenario that does not exist (renamed or removed).
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, basename } from 'node:path';

const root = join(import.meta.dirname, '..');
const args = new Set(process.argv.slice(2));
const SKIP = new Set(['target', 'node_modules', '.git', 'dist']);

function files(dir, test) {
  const out = [];
  for (const name of readdirSync(dir)) {
    if (SKIP.has(name)) continue;
    const path = join(dir, name);
    const info = statSync(path);
    if (info.isDirectory()) out.push(...files(path, test));
    else if (test(path)) out.push(path);
  }
  return out;
}

// ---- scenarios -------------------------------------------------------------
const scenarios = new Map(); // "file: title" -> scenario
for (const path of files(join(root, 'features'), (p) => p.endsWith('.feature'))) {
  const file = basename(path);
  let featureTags = [];
  let pending = [];
  let rule = '';
  readFileSync(path, 'utf8').split(/\r?\n/).forEach((raw, index) => {
    const line = raw.trim();
    if (line.startsWith('@')) { pending.push(...line.split(/\s+/)); return; }
    const feature = line.match(/^Feature:/);
    if (feature) { featureTags = pending; pending = []; return; }
    const ruleMatch = line.match(/^Rule:\s*(.+)/);
    if (ruleMatch) { rule = ruleMatch[1]; pending = []; return; }
    const m = line.match(/^Scenario(?: Outline| Template)?:\s*(.+)/);
    if (m) {
      const title = m[1].trim();
      const key = `${file}: ${title}`;
      if (scenarios.has(key)) console.warn(`duplicate scenario title: ${key}`);
      scenarios.set(key, { file, title, rule, line: index + 1, tags: [...featureTags, ...pending], tests: [] });
      pending = [];
    }
  });
}

// ---- tests and markers -----------------------------------------------------
const MARKER = /\bscenario:\s*([\w.-]+\.feature):\s*(.+?)\s*(?:\*\/)?$/i;
const sources = [
  ...files(root, (p) => p.endsWith('.rs')),
  ...files(join(root, 'verification'), (p) => (p.endsWith('.mjs') || p.endsWith('.ps1')) && !p.endsWith('trace.mjs')),
];
const tests = []; // { name, where }
const dangling = [];
for (const path of sources) {
  const rel = relative(root, path).replaceAll('\\', '/');
  const lines = readFileSync(path, 'utf8').split(/\r?\n/);
  const isRust = path.endsWith('.rs');
  let open = []; // markers waiting for the next test
  let testAttr = false;
  lines.forEach((line, index) => {
    const marker = line.match(MARKER);
    if (marker) { open.push({ key: `${marker[1]}: ${marker[2]}`, where: `${rel}:${index + 1}` }); return; }
    if (isRust && /#\[(tokio::)?test\b/.test(line)) { testAttr = true; return; }
    const fn = isRust
      ? line.match(/^\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)/)
      : line.match(/^\s*(?:async\s+)?function\s+(\w+)|^\s*(?:const|let)\s+(\w+)\s*=\s*(?:async\s*)?\(/);
    if (!fn) return;
    const name = fn[1] ?? fn[2];
    const isTest = !isRust || testAttr || open.length > 0;
    testAttr = false;
    if (!isTest) return;
    const where = `${rel}:${index + 1}`;
    if (isRust) tests.push({ name, where, file: rel });
    for (const m of open) {
      const s = scenarios.get(m.key);
      if (s) s.tests.push(`${name} (${where})`);
      else dangling.push(`${m.where}  ${m.key}`);
    }
    open = [];
  });
  for (const m of open) dangling.push(`${m.where}  ${m.key} (no test follows)`);
}

// ---- report ----------------------------------------------------------------
const exempt = (s) => s.tags.some((t) => ['@wip', '@manual', '@legacy'].includes(t));
const all = [...scenarios.values()];
if (args.has('--json')) {
  console.log(JSON.stringify({ scenarios: all, dangling }, null, 2));
} else {
  const byFile = Map.groupBy(all, (s) => s.file);
  console.log('feature                              scenarios traced  wip  untraced');
  for (const [file, list] of [...byFile].sort()) {
    const traced = list.filter((s) => s.tests.length).length;
    const wip = list.filter((s) => s.tags.includes('@wip')).length;
    const untraced = list.filter((s) => !s.tests.length && !exempt(s)).length;
    console.log(`${file.padEnd(37)}${String(list.length).padStart(9)}${String(traced).padStart(7)}${String(wip).padStart(5)}${String(untraced).padStart(10)}`);
  }
  const traced = all.filter((s) => s.tests.length).length;
  console.log(`\n${traced} of ${all.length} scenarios traced to ${new Set(all.flatMap((s) => s.tests)).size} tests (${tests.length} Rust tests found).`);

  const wipDone = all.filter((s) => s.tags.includes('@wip') && s.tests.length);
  if (wipDone.length) {
    console.log('\n@wip scenarios that now have tests (drop the tag once they pass):');
    for (const s of wipDone) console.log(`  ${s.file}:${s.line}  ${s.title}`);
  }
  if (dangling.length) {
    console.log('\nMarkers naming no scenario (renamed or removed):');
    for (const d of dangling) console.log(`  ${d}`);
  }
  const untraced = all.filter((s) => !s.tests.length && !exempt(s));
  if (untraced.length && (args.has('--untraced') || args.has('--suggest') || args.has('--strict'))) {
    console.log('\nUntraced scenarios:');
    for (const s of untraced) {
      console.log(`  ${s.file}:${s.line}  ${s.title}`);
      if (args.has('--suggest')) for (const t of suggest(s)) console.log(`      ? ${t}`);
    }
  }
}

// Word overlap between a scenario title and test names, to seed markers by hand.
function words(text) {
  const stop = new Set(['a', 'an', 'the', 'and', 'or', 'of', 'to', 'in', 'is', 'are', 'its', 'it', 'on', 'for', 'with', 'without', 'by', 'from', 'one', 'i', 'my', 'be', 'not', 'no', 'as', 'at', 'that', 'this']);
  return new Set(text.toLowerCase().split(/[^a-z0-9]+/)
    .filter((w) => w.length > 2 && !stop.has(w))
    .map((w) => w.replace(/(ing|ed|es|s)$/, '')));
}
function suggest(s) {
  const want = words(`${s.title} ${s.file.replace('.feature', '')}`);
  return tests
    .map((t) => {
      const have = words(`${t.name} ${basename(t.file, '.rs')}`);
      let score = 0;
      for (const w of want) if (have.has(w)) score++;
      return { t, score };
    })
    .filter((x) => x.score >= 2)
    .sort((a, b) => b.score - a.score)
    .slice(0, 3)
    .map((x) => `${x.t.name} (${x.t.where})`);
}

process.exitCode = dangling.length || (args.has('--strict') && all.some((s) => !s.tests.length && !exempt(s))) ? 1 : 0;
