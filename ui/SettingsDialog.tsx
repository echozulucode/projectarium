import { useEffect, useRef, useState } from "react";
import { invoke } from "./ipc";
import { Archive, Clock, Gauge } from "lucide-react";
import { checkForUpdate, installUpdate, useUpdate } from "./updates";

type Preferences = { months: number; workers: number };
const key = "projectarium.preferences.v1";
const defaults = { months: 6, workers: 3 };
const valid = (p: Preferences) =>
  Number.isInteger(p.months) &&
  p.months >= 1 &&
  p.months <= 120 &&
  [1, 2, 3].includes(p.workers);

export function loadPreferences(): Preferences {
  try {
    const p = JSON.parse(localStorage.getItem(key) ?? "null");
    if (p && valid(p)) return { months: p.months, workers: p.workers };
  } catch {
    /* Fall back to browsing all projects. */
  }
  return defaults;
}

export function SettingsDialog({
  value,
  save,
  close,
}: {
  value: Preferences;
  save: (p: Preferences) => void;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [months, setMonths] = useState(String(value.months));
  const [workers, setWorkers] = useState(value.workers);
  const [folder, setFolder] = useState("");
  const [error, setError] = useState("");
  const [version, setVersion] = useState("");
  const update = useUpdate();
  useEffect(() => {
    dialog.current?.showModal();
    invoke<string>("archive_location")
      .then(setFolder)
      .catch(() => setFolder("Location unavailable"));
    invoke<string>("app_version")
      .then(setVersion)
      .catch(() => {});
  }, []);
  const draft = { months: Number(months), workers };
  return (
    <dialog
      className="preferences"
      ref={dialog}
      onClose={close}
      aria-labelledby="settings-title"
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (!valid(draft)) return;
          try {
            localStorage.setItem(key, JSON.stringify(draft));
          } catch {
            setError("Could not save settings on this device.");
            return;
          }
          save(draft);
        }}
      >
        <h2 id="settings-title">Project settings</h2>
        <section>
          <h3>
            <Clock />
            Older projects
          </h3>
          <label>
            Inactive for at least{" "}
            <input
              data-testid="months"
              type="number"
              required
              min={1}
              max={120}
              value={months}
              onChange={(e) => setMonths(e.target.value)}
            />{" "}
            months
          </label>
          <p>
            All projects appear by default. The Older projects filter uses the
            latest known source write or commit. Copies can change file dates.
          </p>
        </section>
        <section>
          <h3>
            <Gauge />
            Background checks
          </h3>
          <label>
            Projects checked at once
            <select
              data-testid="workers"
              value={workers}
              onChange={(e) => setWorkers(Number(e.target.value))}
            >
              <option value={1}>1 · Light</option>
              <option value={2}>2 · Balanced</option>
              <option value={3}>3 · Fast</option>
            </select>
          </label>
          <p>
            Choose fewer concurrent checks to leave more resources for other
            apps.
          </p>
        </section>
        <section>
          <h3>
            <Archive />
            Archive location
          </h3>
          <code data-testid="archive-location">{folder}</code>
          <p>
            Each verified ZIP stays with its manifest and receipt. Archives are
            unencrypted. Review each project before creating a ZIP.
          </p>
        </section>
        {error && <div role="alert">{error}</div>}
        {version && (
          <p>
            <small data-testid="app-version">Projectarium {version}</small>
          </p>
        )}
        <section>
          <h3>Updates</h3>
          {update.kind === "available" ? (
            <button type="button" onClick={() => void installUpdate(update.update)}>
              Install {update.update.version}
            </button>
          ) : (
            <button
              type="button"
              disabled={update.kind === "checking" || update.kind === "installing"}
              onClick={() => void checkForUpdate()}
            >
              Check for updates
            </button>
          )}
          {update.kind !== "idle" && (
            <p role="status">
              {update.kind === "checking"
                ? "Checking…"
                : update.kind === "current"
                  ? "Projectarium is up to date."
                  : update.kind === "available"
                    ? "Cleanups you started finish first, then setup runs and Projectarium reopens."
                    : update.kind === "installing"
                      ? update.status + (update.percent !== undefined ? ` · ${update.percent}%` : "")
                      : update.message}
            </p>
          )}
        </section>
        <div className="buttons">
          <button type="button" onClick={close}>
            Cancel
          </button>
          <button
            className="primary"
            data-testid="save-settings"
            disabled={!valid(draft)}
          >
            Save settings
          </button>
        </div>
      </form>
    </dialog>
  );
}
