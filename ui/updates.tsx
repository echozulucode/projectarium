// In-app updates, after One-Page: a quiet check at startup, a notice with
// what is new, download progress, then a passive setup. Waiting cleanups
// finish and indexing stops on its own first (R6.36, R6.38).
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Download, X } from "lucide-react";
import { invoke } from "./ipc";

export type Available = { version: string; notes: string };
type Stage =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "current" }
  | { kind: "available"; update: Available }
  | { kind: "installing"; update: Available; status: string; percent?: number }
  | { kind: "failed"; message: string; update?: Available };

let shared: Stage = { kind: "idle" };
const watchers = new Set<(s: Stage) => void>();
function set(next: Stage) {
  shared = next;
  for (const w of watchers) w(next);
}

export async function checkForUpdate(quiet = false) {
  if (shared.kind === "checking" || shared.kind === "installing") return;
  set({ kind: "checking" });
  try {
    const update = await invoke<Available | null>("check_update");
    set(update ? { kind: "available", update } : { kind: "current" });
  } catch (e) {
    // A startup check stays silent when updates do not apply to this copy
    // or the network is down; asking again from Settings says why.
    set(quiet ? { kind: "idle" } : { kind: "failed", message: String(e) });
  }
}

export async function installUpdate(update: Available) {
  set({ kind: "installing", update, status: "Downloading" });
  const stops = [
    listen<[number, number | null]>("update-progress", ({ payload: [got, total] }) => {
      if (shared.kind !== "installing") return;
      const percent = total ? Math.min(100, Math.round((got / total) * 100)) : undefined;
      set({ ...shared, status: "Downloading", percent });
    }),
    listen<string>("update-status", ({ payload }) => {
      if (shared.kind === "installing")
        set({ ...shared, status: payload, percent: undefined });
    }),
  ];
  try {
    await invoke("install_update", { version: update.version });
    // Setup takes over and closes the app.
    if (shared.kind === "installing")
      set({ ...shared, status: "Setup is starting. Projectarium will close and reopen." });
  } catch (e) {
    set({ kind: "failed", message: String(e), update });
  } finally {
    for (const stop of stops) void stop.then((s) => s());
  }
}

export function useUpdate(): Stage {
  const [stage, setStage] = useState(shared);
  useEffect(() => {
    watchers.add(setStage);
    return () => {
      watchers.delete(setStage);
    };
  }, []);
  return stage;
}

/** The main window's update notice. */
export function UpdateNotice() {
  const stage = useUpdate();
  const [hidden, setHidden] = useState("");
  useEffect(() => {
    // Once, a little after startup, so the list comes first.
    const timer = setTimeout(() => void checkForUpdate(true), 4000);
    return () => clearTimeout(timer);
  }, []);
  if (stage.kind !== "available" && stage.kind !== "installing" && !(stage.kind === "failed" && stage.update))
    return null;
  const update = stage.kind === "failed" ? stage.update! : stage.update;
  if (hidden === update.version && stage.kind !== "installing") return null;
  return (
    <div className="update-notice" data-testid="update-notice" role="status">
      <section>
        <strong>Projectarium {update.version} is available</strong>
        {stage.kind === "installing" ? (
          <>
            <small data-testid="update-stage">
              {stage.status}
              {stage.percent !== undefined ? ` · ${stage.percent}%` : "…"}
            </small>
            <progress value={stage.percent} max={100} />
          </>
        ) : stage.kind === "failed" ? (
          <small className="update-error">{stage.message}</small>
        ) : (
          <small>Cleanups you started finish first; indexing stops on its own.</small>
        )}
        {update.notes.trim() && stage.kind !== "installing" && (
          <details>
            <summary>What's new</summary>
            <p className="update-notes">{update.notes.trim()}</p>
          </details>
        )}
      </section>
      {stage.kind !== "installing" && (
        <>
          <button
            className="primary"
            data-testid="update-install"
            onClick={() => void installUpdate(update)}
          >
            <Download /> {stage.kind === "failed" ? "Try again" : "Install"}
          </button>
          <button aria-label="Later" title="Later" onClick={() => setHidden(update.version)}>
            <X />
          </button>
        </>
      )}
    </div>
  );
}
