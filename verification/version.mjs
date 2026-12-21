import { readFileSync } from "node:fs";
// The version under test: the one the installer is built with.
export const version = JSON.parse(
  readFileSync(new URL("../desktop/tauri.conf.json", import.meta.url), "utf8"),
).version;
