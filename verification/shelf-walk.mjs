// The Archive section in the native desktop: ZIPs dropped into and moved
// out of the archive folder by hand, browsing, search and preview.
// Run with `node verification/walk.mjs --shelf`.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  readdirSync,
  renameSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";

const q = (test) => "document.querySelector('[data-testid=" + test + "]')";
const all = (test) => "document.querySelectorAll('[data-testid=" + test + "]')";

// Windows tar writes ZIP files with -a.
function zip(source, folder, output) {
  execFileSync(
    join(process.env.SystemRoot, "System32", "tar.exe"),
    ["-a", "-c", "-f", output, "-C", source, folder],
    { windowsHide: true },
  );
}

export async function shelfWalk({ evaluate, until, home, scratch, capture }) {
  const press = async (test) => {
    await until("!!" + q(test) + "?.matches(':not(:disabled)')");
    await evaluate(q(test) + ".click()");
  };
  const typeInto = (test, value) =>
    evaluate(`(() => {
      const input = ${q(test)};
      const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
      set.call(input, ${JSON.stringify(value)});
      input.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
  const archives = join(home, "Archives");
  const cache = join(home, "ArchiveIndex");

  await until("document.querySelectorAll('.card').length===1");
  await press("archive-view");
  await until("!!" + q("shelf-empty"));
  // Looking does not create the folder; opening it would.
  assert(!existsSync(archives));

  // A ZIP the owner made elsewhere and dropped in by hand.
  const source = join(scratch, "zip-source");
  mkdirSync(join(source, "field-notes", "logs"), { recursive: true });
  writeFileSync(
    join(source, "field-notes", "README.md"),
    "# Field notes\nSaved measurements.\n",
  );
  writeFileSync(
    join(source, "field-notes", "logs", "survey-2025.log"),
    "line one\nline two\n",
  );
  mkdirSync(archives, { recursive: true });
  zip(source, "field-notes", join(archives, "field-notes.zip"));
  await press("shelf-refresh");
  await until(all("shelf-archive") + ".length===1");
  assert.match(await evaluate(q("shelf-count") + ".innerText"), /^1 ZIP/);
  assert.equal(readdirSync(cache).length, 1);

  // Browse into a folder and preview a text file.
  await press("shelf-archive");
  await until("!!document.querySelector('[data-path=\"field-notes/\"]')");
  await evaluate(
    "document.querySelector('[data-path=\"field-notes/\"]').click()",
  );
  await until(
    "!!document.querySelector('[data-path=\"field-notes/README.md\"]')",
  );
  await evaluate(
    "document.querySelector('[data-path=\"field-notes/README.md\"]').click()",
  );
  await until("!!" + q("shelf-text"));
  assert.match(
    await evaluate(q("shelf-text") + ".textContent"),
    /Saved measurements/,
  );
  assert(await evaluate("!!" + q("shelf-save")));

  // Filter inside the archive and search across archives.
  await typeInto("shelf-filter", "survey");
  await until(all("shelf-file") + ".length===1");
  await typeInto("shelf-search", "LOGS 2025");
  await until(all("shelf-hit") + ".length===1");
  assert.match(
    await evaluate(q("shelf-hit") + ".innerText"),
    /field-notes\/logs\/survey-2025\.log/,
  );
  await evaluate(q("shelf-hit") + ".click()");
  await until(
    "(" + q("shelf-text") + "?.textContent ?? '').includes('line two')",
  );
  await capture("archive-shelf");
  await typeInto("shelf-search", "no-such-name");
  await until("!!" + q("shelf-no-match"));
  await typeInto("shelf-search", "");
  await until(all("shelf-archive") + ".length===1");

  // Moved out by hand: the window coming back is enough to drop it.
  const moved = join(scratch, "moved-out.zip");
  renameSync(join(archives, "field-notes.zip"), moved);
  await evaluate("window.dispatchEvent(new Event('focus'))");
  await until("!!" + q("shelf-empty"));
  assert.equal(readdirSync(cache).length, 0);
  assert(existsSync(moved));

  // And back in, in a subfolder.
  mkdirSync(join(archives, "2025"));
  renameSync(moved, join(archives, "2025", "field-notes.zip"));
  await press("shelf-refresh");
  await until(all("shelf-archive") + ".length===1");
  assert.equal(
    await evaluate(q("shelf-archive") + ".dataset.archive"),
    "Archives/2025/field-notes.zip",
  );
  await press("archive-view");
  await until("!" + q("archive-shelf"));
}
