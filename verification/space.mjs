import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const ui = createRequire(new URL("../ui/package.json", import.meta.url));
const { renderToStaticMarkup } = ui("react-dom/server");
const { createServer } = ui("vite");
const server = await createServer({
  root: fileURLToPath(new URL("../ui/", import.meta.url)),
  configFile: false,
  envFile: false,
  server: { middlewareMode: true, hmr: false, watch: null },
  optimizeDeps: { noDiscovery: true },
  esbuild: { jsx: "automatic" },
});
const { SpaceReceipt } = await server
  .ssrLoadModule("/SpaceReceipt.tsx")
  .finally(() => server.close());
const sample = (free, drive = "C:") => ({ drive, free });
const render = (kind, before, after) =>
  renderToStaticMarkup(SpaceReceipt({ kind, bytes: 123, before, after }));

test("ZIP size and free-space change are independent", () => {
  const html = render("archive", sample(700), sample(500));
  assert.match(html, /123 ZIP bytes added/);
  assert.match(html, /-200 bytes/);
  assert.match(html, /No space reclaimed/);
});

test("retained cleanup bytes do not count as reclaimed space", () => {
  const html = render("cleanup", sample(500), sample(515));
  assert.match(html, /123 bytes moved to quarantine/);
  assert.match(html, /\+15 bytes/);
  assert.match(html, /No space reclaimed/);
  assert.match(render("cleanup", sample(500), sample(500)), />0 bytes</);
});

test("missing or incomparable readings cannot produce a delta", () => {
  for (const after of [null, sample(550, "D:")]) {
    const html = render("archive", sample(500), after);
    assert.match(html, /C: 500 bytes/);
    assert.match(html, /Change in free space<strong>Unavailable/);
  }
  assert.equal(render("cleanup", null, null).match(/Unavailable/g).length, 3);
});

test("deletion distinguishes logical bytes from measured drive changes", () => {
  const html = render("delete", sample(100), sample(110));
  assert.match(html, /123 bytes deleted/);
  assert.match(html, /\+10 bytes/);
  assert.doesNotMatch(html, /No space reclaimed|quarantine/);
  assert.match(render("delete", sample(100), null), /Unavailable/);
});
