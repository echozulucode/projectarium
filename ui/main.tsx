import { useOutputSizes } from "./OutputSizes";
import { type Counters } from "./IndexingDetails";
import { IndexingPanel, indexingPercent, type Problem } from "./IndexingPanel";
import { Markdown } from "./Markdown";
import { cleanupSucceeded, completedProjects, reconcile, type Batch } from "./continuity";
import { useReadingPosition } from "./useReadingPosition";
import { FolderMenu } from "./FolderMenu";
import { Removal } from "./Removal";
import { SettingsDialog, loadPreferences } from "./SettingsDialog";
import { UpdateNotice } from "./updates";
import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "./ipc";
import { listen } from "@tauri-apps/api/event";
import {
  Archive,
  Clock3,
  Copy,
  BookOpen,
  Check,
  PanelLeft,
  PanelRight,
  FolderGit2,
  CircleAlert,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  GitBranch,
  HardDrive,
  Layers,
  Library,
  Plus,
  RefreshCw,
  History,
  Search,
  ShieldCheck,
  Settings,
  X,
  FilePen,
  Moon,
  Zap,
  Eraser,
} from "lucide-react";
import "./style.css";
import { KeeperDialog, KeeperButton, type KeeperChoice } from "./Keeper";
import { SpaceReceipt, size, size as bytesLabel, type SpaceSample } from "./SpaceReceipt";
import { ageSignal, duplicateGroups, isOlder, lastSignal } from "./triage";
import {
  compareSpace,
  estimate as spaceEstimate,
  total as spaceTotal,
  type CleanupPotential,
  type Estimate,
} from "./potential";
import { DuplicateList } from "./DuplicateList";
import "./library.css";
import {
  CleanupHistory,
  OpenLocation,
  HistorySearch,
  matchesPath,
} from "./RecoveryHistory";
import { type QueueReview } from "./ArchiveQueue";
import { ArchiveShelf } from "./ArchiveShelf";

type Root = {
  id: string;
  path: string;
  nested: boolean;
  folders: boolean;
  single: boolean;
};
type Scan = {
  root: string;
  outcome: string;
  counters: Counters;
  message: string;
};
type Relink = { token: string; id: string; previous: string; path: string };
function RelinkDialog({
  review,
  cancel,
  confirm,
}: {
  review: Relink;
  cancel: () => void;
  confirm: (root: Root) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  async function apply() {
    if (applying || error) return;
    setApplying(true);
    try {
      confirm(await invoke<Root>("apply_relink", { token: review.token }));
    } catch (e) {
      setApplying(false);
      setError(String(e));
    }
  }
  return (
    <dialog
      ref={dialog}
      className="relink"
      onCancel={(e) => {
        if (applying) e.preventDefault();
      }}
      onClose={cancel}
    >
      <h2>Relink this project?</h2>
      <p>
        Update the catalog to follow the same folder at its new location. No
        files will move.
      </p>
      <strong>Previous location</strong>
      <code>
        <bdi>{review.previous}</bdi>
      </code>
      <strong>New location</strong>
      <code>
        <bdi>{review.path}</bdi>
      </code>
      {error && <p role="alert">{error} Cancel and choose the folder again.</p>}
      <div className="bar">
        <button
          data-testid="relink-cancel"
          disabled={applying}
          onClick={cancel}
        >
          Cancel
        </button>
        <button
          data-testid="relink-confirm"
          className="primary"
          disabled={applying || !!error}
          onClick={apply}
        >
          {applying ? "Checking…" : "Relink project"}
        </button>
      </div>
    </dialog>
  );
}
type State = { root: Root; last: Scan; generation: number };
export type Project = {
  candidate: {
    id: string;
    path: string;
    kind: string;
    commit: number | null;
    group: string | null;
    parent: string | null;
  };
  title: string;
  snippet: string;
  license: string;
  license_evidence: string;
  stale: boolean;
  truncated: boolean;
  first_seen: number;
  checked: number;
  roots: string[];
};
type Detail = { project: Project; readme: string };
export type Assessment = {
  id: string;
  checked: number;
  since: number;
  months: number;
  rating: string;
  confidence: string;
  scope: string;
  recent_paths: number | null;
  last_write: number | null;
  folder_modified: number | null;
  last_commit: number | null;
  staged: boolean | null;
  unstaged: boolean | null;
  untracked: boolean | null;
  ignored: boolean | null;
  shallow: boolean | null;
  detached: boolean | null;
  notes: string[];
};
type Mode = "artifacts" | "squeaky";
/** A confirmed cleanup running in the background (R6.36). */
type CleanupJob = {
  id: string;
  mode: Mode;
  projects: [string, string][];
  bytes: number;
  items: number;
  state: "queued" | "running" | "done" | "failed";
  progress: [number, number] | null;
  receipt: ActionReceipt | null;
  space: Readings | null;
  error: string | null;
};
type InspectionItem = {
  path: string;
  group: string;
  decision: string;
  reason: string;
  rule: string | null;
  bytes: number | null;
};
type Inspection = {
  id: string;
  path: string;
  head: string | null;
  index_stamp: string | null;
  inspection: { items: InspectionItem[]; blockers: string[] };
};
type Plan = {
  operation_id: string;
  version: number;
  checked: number;
  expires: number;
  mode: Mode;
  projects: Inspection[];
};

const name = (path: string) => path.split(/[\/\\]/).pop();
const date = (s: number | null) =>
  s === null
    ? "Unknown"
    : new Date(s * 1000).toLocaleDateString(undefined, {
        year: "numeric",
        month: "short",
        day: "numeric",
      });
const kind = (p: Project) =>
  p.candidate.kind === "folder"
    ? "Folder project"
    : p.candidate.kind === "git"
      ? "Git repository"
      : p.candidate.kind;
// All user content remains text (see Markdown.tsx), with a node budget so a
// README full of line breaks cannot flood the webview.
function Preview({ text }: { text: string }) {
  if (!text.trim()) return <p>No readable README indexed.</p>;
  if (
    text.split("\n", 1501).length > 1500 ||
    text.split("`", 1501).length > 1500
  )
    return <pre>{text}</pre>;
  return (
    <div className="preview">
      <Markdown text={text} />
    </div>
  );
}

const when = (s: number) => new Date(s * 1000).toLocaleString();
const activityFilters = {
  older: "Older projects",
  space: "Older · most space",
  quiet: "Dormant or low activity",
  dormant: "Dormant",
  low: "Low activity",
  active: "Active",
  review: "Needs review",
  changes: "Possible local changes",
  unknown: "Unknown",
  unchecked: "Not checked",
};
function matchesActivity(a: Assessment | undefined, filter: string) {
  if (!filter) return true;
  if (!a) return filter === "unchecked";
  if (filter === "older" || filter === "space") return isOlder(a);
  if (filter === "quiet") return a.rating === "dormant" || a.rating === "low";
  if (filter === "changes") return !!(a.staged || a.unstaged || a.untracked);
  return a.rating === filter;
}
type Signals = {
  remote: string;
  origin: string | null;
  stashes: number | null;
  local_commits: number | null;
  missing_upstream: number | null;
};
export type Observation = {
  id: string;
  git: Signals;
  activity: Assessment;
  protected: boolean;
};
const remoteLabels: Record<string, string> = {
  origin: "Origin configured",
  no_remote: "No remote",
  no_origin: "Remote without origin",
  local: "Local origin",
  unknown: "Remote unknown",
  not_applicable: "Folder project",
};
function localWork(o: Observation) {
  return (
    matchesActivity(o.activity, "changes") ||
    !!(o.git.stashes || o.git.local_commits || o.git.missing_upstream)
  );
}
function activityAge(a: Assessment) {
  const signal = ageSignal(a);
  if (!signal) return "Unknown";
  const start = new Date(signal * 1000);
  const end = new Date(a.checked * 1000);
  const months =
    (end.getUTCFullYear() - start.getUTCFullYear()) * 12 +
    end.getUTCMonth() -
    start.getUTCMonth() -
    Number(end.getUTCDate() < start.getUTCDate());
  if (months < 1) return "Under a month ago";
  return (
    (months >= 12 ? Math.floor(months / 12) + "y " : "") +
    (months % 12 ? (months % 12) + "mo " : "") +
    "ago"
  );
}

function workLabel(a: Assessment) {
  if (matchesActivity(a, "changes")) return "Possible changes";
  return [a.staged, a.unstaged, a.untracked].includes(null)
    ? "Status unknown"
    : "No changes detected";
}
function GitEvidence({ item }: { item: Observation }) {
  const { git } = item;
  return (
    <>
      {item.protected && (
        <p className="blocked">
          Protected · Keep marker or inventory-only location
        </p>
      )}
      {git.remote !== "not_applicable" && (
        <div className="git-evidence">
          <strong>{remoteLabels[git.remote]}</strong>
          <dl>
            <dt>Stashes</dt>
            <dd>{git.stashes ?? "Unknown"}</dd>
            <dt>Branches without upstream</dt>
            <dd>{git.missing_upstream ?? "Unknown"}</dd>
            <dt>Commits outside tracking refs</dt>
            <dd>{git.local_commits ?? "Unknown"}</dd>
          </dl>
          <small>
            Local Git records only. Remote backups have not been checked.
          </small>
        </div>
      )}
    </>
  );
}
function Evidence({
  report: a,
  folder,
}: {
  report: Assessment;
  folder: boolean;
}) {
  return (
    <section data-testid="activity-report" className="evidence">
      <div className="bar">
        <strong>{a.rating}</strong>
        <span>{a.confidence} confidence</span>
      </div>
      <p>
        {a.months} months · {when(a.since)} – {when(a.checked)}
      </p>
      <div className="signals">
        <div>
          Recent paths<strong>{a.recent_paths ?? "Unknown"}</strong>
        </div>
        <div>
          Last write<strong>{date(a.last_write)}</strong>
        </div>
        {!folder && (
          <div>
            Last commit<strong>{date(a.last_commit)}</strong>
          </div>
        )}
      </div>
      {a.folder_modified != null && (
        <p>
          Folder date estimate · {date(a.folder_modified)}. No dated source
          write or commit was found.
        </p>
      )}
      <p>{a.scope}</p>
      {!folder && (
        <div className="flags">
          {(
            [
              "staged",
              "unstaged",
              "untracked",
              "ignored",
              "shallow",
              "detached",
            ] as const
          ).map((flag) => (
            <span key={flag} data-state={String(a[flag])}>
              {flag} · {a[flag] === null ? "unknown" : a[flag] ? "yes" : "no"}
            </span>
          ))}
        </div>
      )}
      {a.notes.map((note, i) => (
        <p key={i}>{note}</p>
      ))}
      <p>This rating cannot authorize removal.</p>
    </section>
  );
}
function CheckoutReport({ project }: { project: Inspection }) {
  const { blockers } = project.inspection;
  const folders = new Set(
    project.inspection.items
      .filter(
        (item) =>
          item.group === "ignored_folder" ||
          (item.group === "artifact" &&
            /^(target|node_modules|\.?venv)$/.test(item.path)),
      )
      .map((item) => item.path),
  );
  const items = project.inspection.items.filter(
    (item) =>
      !item.path
        .split("/")
        .some(
          (_, i, parts) => i > 0 && folders.has(parts.slice(0, i).join("/")),
        ),
  );
  const [limit, setLimit] = useState(100);
  const [decision, setDecision] = useState("");
  const matches = items.filter(
    (item) => !decision || item.decision === decision,
  );
  return (
    <section className="inspection">
      <h3>{name(project.path)}</h3>
      <code>{project.path}</code>
      <details>
        <summary>Checkout evidence</summary>
        <dl>
          <dt>Identity</dt>
          <dd>{project.id}</dd>
          <dt>HEAD</dt>
          <dd>{project.head ?? "Unknown"}</dd>
          <dt>Index stamp</dt>
          <dd>{project.index_stamp ?? "Unknown"}</dd>
        </dl>
      </details>
      {blockers.map((reason, i) => (
        <p key={i} className="blocked">
          <strong>Blocked</strong> · {reason}
        </p>
      ))}
      {items.length === 0 ? (
        <p>No paths listed.</p>
      ) : (
        <>
          <div className="flags">
            {["", ...new Set(items.map((item) => item.decision))].map((key) => (
              <button
                key={key}
                aria-pressed={decision === key}
                onClick={() => {
                  setLimit(100);
                  setDecision(key);
                }}
              >
                {key || "All"} ·{" "}
                {key
                  ? items.filter((item) => item.decision === key).length
                  : items.length}
              </button>
            ))}
          </div>
          {matches.slice(0, limit).map((item, i) => (
            <div key={i} className="item">
              <div className="bar">
                <b>
                  {item.group} · {item.decision}
                </b>
                <span>
                  {item.bytes === null
                    ? "Size unknown"
                    : item.bytes.toLocaleString() + " bytes"}
                </span>
              </div>
              <code>
                <bdi>{item.path}</bdi>
              </code>
              <p>{item.reason}</p>
              {item.rule && (
                <div>
                  Rule · <code>{item.rule}</code>
                </div>
              )}
            </div>
          ))}
          {matches.length > limit && (
            <button onClick={() => setLimit(limit + 100)}>
              Show more paths
            </button>
          )}
        </>
      )}
    </section>
  );
}
type CleanupEntry = {
  recycle: boolean;
  revision_hint: string;
  recommended: boolean;
  directory: boolean;
  head: string;
  index_stamp: string;
  id: string;
  checkout_id: string;
  source: string;
  destination: string;
  bytes: number;
  reason: string;
};
type CleanupOptions = {
  reused: number;
  direct_confirmation: boolean;
  warnings: string[];
  version: number;
  operation_id: string;
  expires: number;
  mode: Mode;
  entries: CleanupEntry[];
  exclusions: string[];
};
type ActionReceipt = {
  permanent: boolean;
  version: number;
  operation_id: string;
  mode: Mode;
  finished: number;
  receipt_path: string;
  items: {
    entry: CleanupEntry;
    deleted_bytes: number;
    reclaimed_bytes: number;
    status: string;
    message: string;
  }[];
  exclusions: string[];
};

const sampleSpace = () =>
  invoke<SpaceSample | null>("space_sample").catch(() => null);
type Readings = { before: SpaceSample | null; after: SpaceSample | null };

type CleanupDraft = CleanupOptions & { snapshot: Plan };
type PriorOutput = Map<
  string,
  { hint: string; checked: boolean; source: string; recoverable: boolean }
>;
const outputKey = (entry: CleanupEntry) =>
  JSON.stringify([entry.checkout_id, entry.source, entry.directory]);
type InspectionResult = {
  prior?: PriorOutput;
  snapshot: Plan;
  options?: CleanupOptions;
  failure?: string;
};

function FileMove({
  entry,
  deleting,
}: {
  entry: CleanupEntry;
  deleting?: boolean;
}) {
  return (
    <div className="move">
      <code>
        <bdi>{entry.source}</bdi>
      </code>
      <small>
        {entry.directory ? "Entire folder" : "File"} ·{" "}
        {entry.bytes.toLocaleString()} bytes · {entry.reason}
      </small>
      <details>
        <summary>
          {deleting ? "Git state" : "Quarantine destination and Git state"}
        </summary>
        <dl>
          {!deleting && (
            <>
              <dt>Destination</dt>
              <dd>
                <code>
                  <bdi>{entry.destination}</bdi>
                </code>
              </dd>
            </>
          )}
          <dt>HEAD</dt>
          <dd>
            <code>{entry.head || "No first commit"}</code>
          </dd>
          <dt>Index</dt>
          <dd>
            <code>{entry.index_stamp}</code>
          </dd>
        </dl>
      </details>
    </div>
  );
}

function Exclusions({ items }: { items: string[] }) {
  if (!items.length) return null;
  return (
    <details className="exceptions">
      <summary>Excluded from this operation ({items.length})</summary>
      <ul>
        {items.map((reason, i) => (
          <li key={i}>{reason}</li>
        ))}
      </ul>
    </details>
  );
}

function Warnings({ snapshot, extra }: { snapshot: Plan; extra: string[] }) {
  const warnings = snapshot.projects.flatMap(({ path, inspection }) =>
    inspection.blockers.map((reason) => ({ path, reason })),
  );
  if (!warnings.length && !extra.length) return null;
  return (
    <div className="cleanup-warnings" data-testid="cleanup-warning">
      {extra.slice(0, 3).map((message, i) => (
        <p key={message + i}>{message}</p>
      ))}
      {extra.length > 3 && <p>{extra.length - 3} more warnings in details.</p>}
      {warnings.slice(0, 3).map(({ path, reason }, i) => (
        <p key={i}>
          <strong title={path}>
            <bdi>{name(path)}</bdi>
          </strong>{" "}
          · {reason}
        </p>
      ))}
      {warnings.length > 3 && (
        <p>{warnings.length - 3} more warnings in inspection details.</p>
      )}
    </div>
  );
}

function CleanupResult({
  receipt,
  space,
  compact,
}: {
  receipt: ActionReceipt;
  space?: Readings;
  compact?: boolean;
}) {
  const deleting = receipt.permanent;
  const absent = receipt.items.filter((i) => i.status === "already_absent");
  const performed = receipt.items.filter((i) => i.status !== "already_absent");
  const reclaimed = performed.reduce(
    (sum, item) => sum + item.reclaimed_bytes,
    0,
  );
  const success = deleting ? "deleted" : "quarantined";
  const ok = (status: string) => status === success || status === "recycled";
  const moved = receipt.items.filter((item) => ok(item.status));
  const failed = performed.filter((item) => !ok(item.status));
  const recycled = receipt.items
    .filter((i) => i.status === "recycled")
    .reduce((n, i) => n + i.entry.bytes, 0);
  const onlyRecycled =
    deleting && moved.length > 0 && moved.every((i) => i.status === "recycled");
  const cleanedProjects = new Set([...moved, ...absent].map((i) => i.entry.checkout_id)).size;
  const failedProjects = new Set(failed.map((i) => i.entry.checkout_id)).size;
  const total = deleting
    ? performed
        .filter((i) => i.status !== "recycled")
        .reduce((n, i) => n + i.deleted_bytes, 0)
    : moved.reduce((n, i) => n + i.entry.bytes, 0);
  const change =
    space?.before && space.after && space.before.drive === space.after.drive
      ? space.after.free - space.before.free
      : null;
  return (
    <section data-testid="cleanup-receipt">
      <p className="cleanup-count" data-testid="cleanup-summary">
        <strong>
          {deleting ? "Cleaned " : "Moved "}
          {cleanedProjects} {cleanedProjects === 1 ? "project" : "projects"}
        </strong>{" "}
        {!onlyRecycled && (
          <>
            · {size(deleting ? reclaimed || total : total)}{" "}
            {deleting ? "reclaimed" : "moved to quarantine"}
          </>
        )}
        {recycled > 0 && " · " + size(recycled) + " to the Recycle Bin"}
        {absent.length > 0 &&
          " · " + absent.length + (absent.length === 1 ? " folder" : " folders") + " already gone"}
        {failed.length > 0 &&
          " · " + failedProjects + " not cleaned, see below"}
      </p>
      {deleting && !onlyRecycled && (
        <p data-testid="reclaimed" className={compact ? "cleanup-reading" : ""}>
          <strong>Estimated space reclaimed: {size(reclaimed)}</strong>
          <br />
          Free space on {space?.before?.drive ?? "drive"}{" "}
          {change === null ? "unavailable" : size(change, true)} · Other
          activity can affect this reading.
        </p>
      )}
      {failed.map(({ entry, status, message }) => (
        <div className="blocked" key={entry.id} data-testid="cleanup-failure">
          <strong>{status}</strong> · {message}
          <FileMove entry={entry} deleting={deleting} />
        </div>
      ))}
      <details data-testid="cleanup-success">
        <summary>Receipt and disk space</summary>
        {deleting && (
          <p>
            Estimate uses file allocation on NTFS. Shared data counts once.
            Small files may use no separate disk blocks.
          </p>
        )}
        {space && !onlyRecycled && (
          <SpaceReceipt
            kind={deleting ? "delete" : "cleanup"}
            bytes={total}
            {...space}
          />
        )}

        {moved.map(({ entry }) => (
          <FileMove key={entry.id} entry={entry} deleting={deleting} />
        ))}
        {absent.map(({ entry }) => (
          <p key={entry.id} data-testid="already-absent">
            Already gone · <bdi>{entry.source}</bdi> · No space counted
          </p>
        ))}

        <Exclusions items={receipt.exclusions} />
        <p>Receipt file</p>
        <code>{receipt.receipt_path}</code>
        <small>
          {receipt.mode} · {receipt.operation_id} · {when(receipt.finished)}
        </small>
      </details>
    </section>
  );
}

// Matches catalog::CHANGED. The engine reports this when the evidence for a
// selected item moved on; the dialog then inspects again and marks the rows.
const CHANGED = "Something changed since this review opened.";

// One project the review will not touch, and the plain reason why.
type NotCleaned = { id: string; path: string; reason: string };
function notCleaned(snapshot: Plan, plan?: CleanupOptions): NotCleaned[] {
  const ready = new Set(plan?.entries.map((e) => e.checkout_id));
  const rows: NotCleaned[] = [];
  for (const project of snapshot.projects) {
    const own = (plan?.warnings ?? [])
      .filter((w) => w.startsWith(project.path))
      .map((w) =>
        w
          .slice(project.path.length)
          .replace(/^ (·|\/) /, "")
          .trim(),
      );
    if (!ready.has(project.id)) {
      rows.push({
        id: project.id,
        path: project.path,
        reason:
          project.inspection.blockers[0] ??
          own.shift() ??
          "Nothing recognised to clean",
      });
    }
    for (const reason of own)
      rows.push({ id: project.id + reason, path: project.path, reason });
  }
  return rows;
}

function cleanupTitle(paths: string[]) {
  return paths.length === 1
    ? "Clean " + (name(paths[0]) || "project")
    : "Clean " + paths.length + " projects";
}

/** The default total a scope would remove. */
type ScopeTotal = { bytes: number; items: number; saved?: boolean };
function scopeTotal(result: InspectionResult): ScopeTotal | undefined {
  if (!result.options) return undefined;
  const deep = result.snapshot.mode === "squeaky";
  const items = result.options.entries.filter((e) => deep || e.recommended);
  return {
    bytes: items.reduce((sum, e) => sum + e.bytes, 0),
    items: items.length,
  };
}

// Clean and Deep clean are two scopes of one review. The current scope is
// pressed; the other switches without closing the dialog.
function ScopeToggle({
  mode,
  totals,
  disabled,
  pick,
}: {
  mode: Mode;
  totals: Partial<Record<Mode, ScopeTotal>>;
  disabled: boolean;
  pick: (mode: Mode) => void;
}) {
  const scopes = [
    [
      "artifacts",
      "preview-artifacts",
      "Clean",
      "Build, package and cache folders",
    ],
    [
      "squeaky",
      "preview-squeaky",
      "Deep clean",
      "Also everything .gitignore matches",
    ],
  ] as const;
  return (
    <div className="cleanup-scope" role="group" aria-label="Cleanup scope">
      {scopes.map(([scope, test, label, hint]) => {
        const total = totals[scope];
        return (
          <button
            key={scope}
            type="button"
            data-testid={test}
            aria-pressed={mode === scope}
            disabled={disabled || mode === scope}
            title={hint}
            onClick={() => pick(scope)}
          >
            <strong>{label}</strong>
            <small data-testid={test + "-total"}>
              {total === undefined
                ? "…"
                : total.items
                  ? size(total.bytes)
                  : "Nothing"}
              {scope === "squeaky" &&
                total?.items &&
                totals.artifacts !== undefined &&
                total.bytes > totals.artifacts.bytes && (
                  <span className="scope-extra" data-testid="deep-extra">
                    {" "}
                    · +{size(total.bytes - totals.artifacts.bytes)}
                  </span>
                )}
            </small>
          </button>
        );
      })}
    </div>
  );
}

/** Shown while a scope is inspected, so the dialog opens at once. */
function CleanupLoading({
  mode,
  paths,
  progress,
  totals,
  pick,
  close,
}: {
  mode: Mode;
  paths: string[];
  progress: string;
  totals: Partial<Record<Mode, ScopeTotal>>;
  pick: (mode: Mode) => void;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  return (
    <dialog
      className="report cleanup"
      data-testid="cleanup-loading"
      data-mode={mode}
      ref={dialog}
      onClose={close}
    >
      <div className="bar">
        <h2>{cleanupTitle(paths)}</h2>
        <button data-testid="close-report" onClick={close}>
          <X />
          Close
        </button>
      </div>
      <ScopeToggle mode={mode} totals={totals} disabled={false} pick={pick} />
      <div className="job" role="status">
        <progress />
        {progress ||
          "Checking " +
            paths.length +
            (paths.length === 1 ? " project" : " projects")}
      </div>
    </dialog>
  );
}

/** Confirmed cleanups running in the background, newest last (R6.36). */
function CleanupQueue({
  jobs,
  details,
  dismiss,
}: {
  jobs: CleanupJob[];
  details: (job: CleanupJob) => void;
  dismiss: (id?: string) => void;
}) {
  if (!jobs.length) return null;
  const finished = jobs.filter((j) => j.state === "done" || j.state === "failed");
  return (
    <div className="cleanup-queue" data-testid="cleanup-queue" aria-live="polite">
      {jobs.map((job) => {
        const label =
          (job.mode === "squeaky" ? "Deep clean " : "Clean ") +
          (job.projects.length === 1
            ? name(job.projects[0][1]) || "project"
            : job.projects.length + " projects");
        const reclaimed = job.receipt?.items.reduce(
          (n, i) => n + (i.status === "recycled" ? 0 : i.reclaimed_bytes),
          0,
        );
        const problems = job.receipt?.items.filter((i) => !cleanupSucceeded(i.status)) ?? [];
        const status =
          job.state === "queued"
            ? "Waiting · " + size(job.bytes)
            : job.state === "running"
              ? job.progress
                ? "Cleaning " + job.progress[0] + " of " + job.progress[1]
                : "Starting"
              : job.error
                ? job.error
                : problems.length
                  ? size(reclaimed ?? 0) + " reclaimed · " + problems.length + " not cleaned"
                  : size(reclaimed ?? 0) + " reclaimed";
        return (
          <div
            key={job.id}
            className="queue-row"
            data-testid="cleanup-job"
            data-state={job.state}
          >
            <div>
              <strong>{label}</strong>
              <small data-testid="cleanup-job-status">{status}</small>
              {job.state === "running" && (
                <progress
                  value={job.progress?.[0] ? job.progress[0] - 1 : undefined}
                  max={job.progress?.[1]}
                />
              )}
            </div>
            {job.receipt && (
              <button data-testid="cleanup-job-details" onClick={() => details(job)}>
                Details
              </button>
            )}
            {(job.state === "done" || job.state === "failed") && (
              <button
                aria-label="Dismiss"
                data-testid="cleanup-job-dismiss"
                onClick={() => dismiss(job.id)}
              >
                <X />
              </button>
            )}
          </div>
        );
      })}
      {finished.length > 1 && (
        <button className="queue-clear" data-testid="cleanup-jobs-clear" onClick={() => dismiss()}>
          Clear finished
        </button>
      )}
    </div>
  );
}

/** The main window's notice after a cleanup without problems. */
function CleanupNotice({
  receipt,
  space,
  dismiss,
}: {
  receipt: ActionReceipt;
  space?: Readings;
  dismiss: () => void;
}) {
  return (
    <div
      className="cleanup-notice"
      data-testid="cleanup-notice"
      aria-live="polite"
    >
      <CleanupResult receipt={receipt} space={space} compact />
      <button
        data-testid="cleanup-close"
        aria-label="Dismiss"
        onClick={dismiss}
      >
        <X />
      </button>
    </div>
  );
}

// Keep confirmation and receipt independent of watcher refreshes.
function Cleanup({
  result: { options, snapshot, failure, prior },
  completed,
  scopeChanged,
  retry,
  checking,
  stale,
  close,
  refresh,
  switchMode,
  totals,
  other,
  done,
  idle,
  queued,
}: {
  /** The review was confirmed and runs in the background (R6.36). */
  queued: (job: CleanupJob) => void;
  /** The other scope's list, to mark what only Deep clean removes. */
  other?: CleanupEntry[];
  /** Resolves once no inspection for this review is still running. */
  idle: () => Promise<void>;
  result: InspectionResult;
  /** Default totals per scope, once each has been inspected. */
  totals: Partial<Record<Mode, ScopeTotal>>;
  /** A cleanup with no problems ends here; the main window shows a notice. */
  done: (receipt: ActionReceipt, space: Readings) => void;
  completed: (ids: Set<string>) => void;
  scopeChanged: boolean;
  retry: (prior: PriorOutput) => void;
  checking: boolean;
  switchMode: (next: Mode) => void;
  stale: boolean;
  close: () => void;
  refresh: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const mode = snapshot.mode;
  const deep = mode === "squeaky";
  const [selected, setSelected] = useState<string[]>(
    () =>
      options?.entries
        .filter((e) =>
          prior
            ? !!prior.get(outputKey(e))?.checked
            : e.recommended || snapshot.mode === "squeaky",
        )
        .map((e) => e.id) ?? [],
  );
  const [receipt, setReceipt] = useState<ActionReceipt>();
  const [space, setSpace] = useState<Readings>();
  const [error, setError] = useState("");
  const [stage, setStage] = useState("");
  const plan = options;
  const applying = !!stage;
  const invalid = stale || scopeChanged || !!error || checking;
  const [openError, setOpenError] = useState("");
  const currentKeys = new Set(options?.entries.map(outputKey));
  const missing =
    prior && options ? [...prior].filter(([key]) => !currentKeys.has(key)) : [];
  const changed =
    !!prior &&
    !!options?.entries.some(
      (e) => prior.get(outputKey(e))?.hint !== e.revision_hint,
    );
  function recheck() {
    const previous: PriorOutput = new Map(prior);
    for (const entry of options?.entries ?? []) {
      // Keep earlier change marks until the user confirms again.
      previous.set(outputKey(entry), {
        hint: prior?.get(outputKey(entry))?.hint ?? entry.revision_hint,
        recoverable: false,
        checked: selected.includes(entry.id),
        source: entry.source,
      });
    }
    retry(previous);
  }
  const chosen = plan?.entries.filter((e) => selected.includes(e.id)) ?? [];
  // What Deep clean removes beyond Clean (PA-I72); in Clean, what it would add.
  const cleanSources = deep && other ? new Set(other.map((e) => e.source)) : undefined;
  const deepOnly = (e: CleanupEntry) => !!cleanSources && !cleanSources.has(e.source);
  const extra =
    !deep && other
      ? other.filter(
          (e) => !plan?.entries.some((c) => c.source === e.source),
        )
      : [];
  const risky = chosen.filter((e) => !e.recommended);
  const bytes = chosen.reduce((sum, e) => sum + e.bytes, 0);
  const recycled = chosen.reduce((sum, e) => sum + (e.recycle ? e.bytes : 0), 0);
  const projects = new Set(chosen.map((e) => e.checkout_id)).size;
  const skipped = notCleaned(snapshot, plan);
  const reject = (e: unknown) => {
    setError(String(e));
    setStage("");
  };
  useEffect(() => {
    dialog.current?.showModal();
    const progress = listen<[number, number, string]>(
      "cleanup-progress",
      ({ payload: [n, total, id] }) => {
        setStage((s) =>
          s
            ? "Cleaning " +
              n +
              " of " +
              total +
              " · " +
              (name(snapshot.projects.find((p) => p.id === id)?.path ?? "") ||
                "Project")
            : "",
        );
      },
    );
    return () => {
      void progress.then((stop) => stop());
    };
  }, []);
  useEffect(() => {
    dialog.current?.scrollTo(0, 0);
  }, [receipt, error]);
  const canApply =
    chosen.length > 0 && !stage && !invalid && !receipt && !!plan;
  async function apply() {
    if (!canApply || !plan) return;
    setStage("Starting…");
    dialog.current?.scrollTo(0, 0);
    try {
      await idle();
      // Confirming binds the selection to a live check and queues it; the
      // cleanup itself runs in the background (R6.36).
      const job = await invoke<CleanupJob>("queue_cleanup", {
        operationId: plan.operation_id,
        selected,
        risky: risky.map((e) => e.id),
      });
      setStage("");
      queued(job);
    } catch (e) {
      if (String(e).startsWith(CHANGED)) {
        // Inspect again for the same projects, keep the user's choices and
        // mark what changed. Nothing was touched, so no catalog refresh.
        setStage("");
        recheck();
        return;
      }
      reject(e);
      refresh();
    }
  }
  const tracked =
    !deep &&
    options &&
    snapshot.projects.map((project) => {
      const marker = "Tracked file inside the environment: ";
      const file =
        project.inspection.items.find(
          (i) => i.group === "protected" && i.reason === "Tracked by Git",
        )?.path ??
        project.inspection.items
          .find((i) => i.reason.startsWith(marker))
          ?.reason.slice(marker.length);
      return (
        file && (
          <p key={project.id}>
            <bdi>
              {name(project.path)} / {file}
            </bdi>{" "}
            is tracked by Git and stays in place.{" "}
            <button
              data-testid="open-tracked"
              disabled={invalid || !!stage}
              onClick={() => {
                setOpenError("");
                invoke("open_tracked_folder", {
                  operationId: options.operation_id,
                  id: project.id,
                }).catch((e) => setOpenError(String(e)));
              }}
            >
              Open containing folder
            </button>
          </p>
        )
      );
    });
  const title = receipt
    ? receipt.items.some((i) => !cleanupSucceeded(i.status))
      ? "Cleanup finished with problems"
      : "Cleanup complete"
    : cleanupTitle(snapshot.projects.map((p) => p.path));
  const action =
    (deep ? "Deep clean " : "Clean ") +
    (projects > 1 ? projects + " projects · " : "") +
    size(bytes);
  return (
    <dialog
      className="report cleanup"
      data-testid="preview-report"
      data-mode={mode}
      ref={dialog}
      onClose={close}
      onCancel={(e) => {
        if (applying || checking) e.preventDefault();
      }}
    >
      <div className="bar">
        <h2>{title}</h2>
        <button
          data-testid={receipt ? "cleanup-close" : "close-report"}
          disabled={applying || checking}
          onClick={close}
        >
          <X />
          Close
        </button>
      </div>
      {!receipt && (
        <ScopeToggle
          mode={mode}
          totals={totals}
          disabled={!!stage || stale || scopeChanged}
          pick={switchMode}
        />
      )}
      {stage && (
        <div className="job" role="status">
          <progress />
          {stage}
        </div>
      )}
      {error && (
        <p className="blocked" data-testid="cleanup-error" role="alert">
          {error}
        </p>
      )}

      {receipt ? (
        <CleanupResult receipt={receipt} space={space} />
      ) : (
        <>
          {failure && (
            <p className="blocked" role="alert">
              Nothing can be cleaned right now · {failure}
            </p>
          )}
          {scopeChanged && !applying && (
            <p role="alert">
              The selection changed. Close this and clean the projects again.
            </p>
          )}
          {stale && !scopeChanged && !applying && (
            <p role="alert">The catalog was refreshed. Check again first.</p>
          )}
          {changed && !applying && (
            <p role="alert" data-testid="cleanup-changed">
              {CHANGED} Changed items are marked. Nothing was cleaned yet.
            </p>
          )}
          {plan && !stale && !scopeChanged && !applying && (
            <small data-testid="inventory-source" data-reused={plan.reused}>
              {plan.reused
                ? plan.reused === snapshot.projects.length
                  ? "Saved results. Selected items will be checked again."
                  : `Saved results for ${plan.reused} of ${snapshot.projects.length} projects. Selected items will be checked again.`
                : "Checked when opened."}
            </small>
          )}
          {(stale || failure || !!error || !!plan?.reused) &&
            !scopeChanged && !stage && (
            <button
              data-testid="recheck-output"
              disabled={checking}
              onClick={recheck}
            >
              <RefreshCw /> {checking ? "Checking…" : "Check again"}
            </button>
          )}
          {!!missing.length && (
            <div className="cleanup-warnings">
              {missing.map(([key, item]) => (
                <p key={key}>
                  <bdi>{item.source}</bdi> · No longer eligible
                </p>
              ))}
            </div>
          )}
          {!plan?.entries.length && tracked}
          {openError && <p role="alert">{openError}</p>}

          {plan &&
            (plan.entries.length ? (
              <>
                <p className="cleanup-headline" data-testid="cleanup-ready">
                  <strong>{size(bytes - recycled)}</strong>{" "}
                  {deep ? (
                    <>
                      to delete permanently · <strong>{size(recycled)}</strong>{" "}
                      to the Recycle Bin
                    </>
                  ) : (
                    "of build output to delete"
                  )}
                  {projects > 1 && " from " + projects + " projects"}
                  {chosen.length < plan.entries.length &&
                    " · " +
                      (plan.entries.length - chosen.length) +
                      " unticked in details"}
                </p>
                <div className="cleanup-controls">
                  <small data-testid="move-impact">
                    {deep
                      ? "Recycled files still use space until you empty the Recycle Bin. See Details for each item's destination."
                      : "Build output is deleted and can be rebuilt. It isn't moved to the Recycle Bin."}
                  </small>
                  <button
                    data-testid="cleanup-apply"
                    className="primary"
                    disabled={!canApply}
                    onClick={apply}
                  >
                    {action}
                  </button>
                </div>
              </>
            ) : (
              <p className="cleanup-headline">
                {deep
                  ? "Nothing that .gitignore matches can be removed."
                  : "Nothing to clean."}
                <small data-testid="cleanup-reason">
                  {" "}
                  {plan.warnings[0] ?? plan.exclusions[0] ?? skipped[0]?.reason}
                </small>
              </p>
            ))}
          <details
            className="cleanup-evidence"
            data-testid="cleanup-evidence"
            open={changed}
          >
            <summary>
              Details
              {!!plan?.entries.length &&
                " · " +
                  plan.entries.length +
                  (plan.entries.length === 1 ? " item" : " items")}
              {!!skipped.length && " · " + skipped.length + " not cleaned"}
            </summary>
            {!!plan?.entries.length && (
              <section data-testid="cleanup-items">
                <h3 className="cleanup-group">Items to clean</h3>
                <div className="move-list">
                  {plan.entries.map((entry) => (
                    <section key={entry.id}>
                      <label className="output-row">
                        <input
                          type="checkbox"
                          data-testid="cleanup-entry"
                          data-directory={entry.directory}
                          disabled={!!stage || invalid}
                          checked={selected.includes(entry.id)}
                          onChange={(e) =>
                            setSelected(
                              e.target.checked
                                ? [...selected, entry.id]
                                : selected.filter((id) => id !== entry.id),
                            )
                          }
                        />
                        {entry.directory ? (
                          <Folder size={17} />
                        ) : (
                          <FileText size={17} />
                        )}
                        <strong>
                          <bdi>
                            {snapshot.projects.length > 1 &&
                              (name(
                                snapshot.projects.find(
                                  (p) => p.id === entry.checkout_id,
                                )?.path ?? "",
                              ) ?? "") + " / "}
                            {name(entry.source)}
                          </bdi>
                          {prior &&
                            prior.get(outputKey(entry))?.hint !==
                              entry.revision_hint && (
                              <small
                                className="changed-output"
                                data-testid="changed-output"
                              >
                                {" "}
                                {prior.has(outputKey(entry))
                                  ? "Changed"
                                  : "New"}
                              </small>
                            )}
                        </strong>
                        <span>
                          {entry.directory ? "Folder" : "File"} ·{" "}
                          {size(entry.bytes)}
                          {deep &&
                            (entry.recycle ? " · Recycle Bin" : " · Permanent")}
                          {deepOnly(entry) && (
                            <em className="deep-only" data-testid="deep-only">
                              {" "}
                              · Deep clean only
                            </em>
                          )}
                        </span>
                      </label>
                      <small className="output-path">
                        <bdi>{entry.source}</bdi>
                      </small>
                    </section>
                  ))}
                </div>
              </section>
            )}
            {extra.length > 0 && (
              <section data-testid="deep-adds">
                <h3 className="cleanup-group">
                  Deep clean also removes · {size(extra.reduce((n, e) => n + e.bytes, 0))}
                </h3>
                {extra.slice(0, 12).map((e) => (
                  <p key={e.id} className="output-path">
                    <bdi>{e.source}</bdi> · {size(e.bytes)}
                    {e.recycle ? " · Recycle Bin" : ""}
                  </p>
                ))}
                {extra.length > 12 && <small>and {extra.length - 12} more</small>}
              </section>
            )}
            {!!skipped.length && (
              <section className="cleanup-skipped" data-testid="not-cleaned">
                <h3 className="cleanup-group">Not cleaned</h3>
                {skipped.map((row) => (
                  <p key={row.id}>
                    <strong title={row.path}>
                      <bdi>{name(row.path)}</bdi>
                    </strong>{" "}
                    · {row.reason}
                  </p>
                ))}
              </section>
            )}
            {!!plan?.entries.length && tracked}
            <h3 className="cleanup-group">Evidence</h3>
            <p>Checked {when(snapshot.checked)}</p>
            <p>
              Sizes are file sizes. Every item is checked again right before it
              is cleaned.
            </p>
            {plan?.entries.map((entry) => (
              <FileMove key={entry.id} entry={entry} deleting />
            ))}
            {plan && <Exclusions items={plan.exclusions} />}
            <code>
              v{(plan ?? snapshot).version} · {(plan ?? snapshot).operation_id}
            </code>
            {snapshot.projects.map((project) => (
              <CheckoutReport key={project.id} project={project} />
            ))}
          </details>
        </>
      )}
    </dialog>
  );
}

function ProjectTile({ project }: { project: Project }) {
  const label = name(project.candidate.path) || "?";
  const colors = [
    "#79a4ff",
    "#c39afa",
    "#f2bb69",
    "#62c9ae",
    "#e78d93",
    "#76c3e8",
  ];
  const hue = Array.from(label).reduce(
    (v, c) => (v * 31 + c.charCodeAt(0)) >>> 0,
    0,
  );
  const initials = Array.from(
    label
      .split(/[^\p{L}\p{N}]+/u)
      .filter(Boolean)
      .map((word) => Array.from(word)[0])
      .join(""),
  )
    .slice(0, 2)
    .join("")
    .toUpperCase();
  return (
    <span className="tile" style={{ color: colors[hue % colors.length] }}>
      <svg viewBox="0 0 80 64" aria-hidden="true">
        <path
          fill="currentColor"
          opacity=".62"
          d="M5 13Q5 6 12 6H29L37 14H68Q75 14 75 21V50H5Z"
        />
        <rect x="10" y="18" width="60" height="30" rx="4" fill="#eff4ff" />
        <path
          fill="currentColor"
          d="M3 27Q3 22 9 22H71Q77 22 77 27L74 53Q74 59 68 59H12Q6 59 6 53Z"
        />
        <text
          x="40"
          y="48"
          textAnchor="middle"
          fontSize="22"
          fontWeight="650"
          fill="#121418"
        >
          {initials}
        </text>
      </svg>
      {project.candidate.kind === "folder" ? <Folder /> : <GitBranch />}
    </span>
  );
}
type ArchivePlan = {
  id: string;
  source: string;
  destination: string;
  expires: number;
  git: string | null;
  files: { path: string; bytes: number; directory: boolean }[];
  optional: string[];
  secrets: string[];
};
type ArchiveReceipt = {
  id: string;
  source: string;
  destination: string;
  sha256: string;
  bytes: number;
  finished: number;
  excluded: string[];
  restored: string[];
};
type ArchiveClean = "artifacts" | "squeaky" | null;
type Omission = { path: string; reason: string; keep: boolean };
type ArchivePreview = {
  source: string;
  destination: string;
  files: number;
  bytes: number;
  omitted: Omission[];
  ignored: number;
  ignored_bytes: number;
  secrets: string[];
  history: string | null;
  removable: boolean;
};
function ArchiveReview({
  plan,
  apply,
  remove,
}: {
  plan: ArchivePlan;
  apply: (excluded: string[]) => void;
  remove: boolean;
}) {
  const [excluded, setExcluded] = useState(new Set<string>());
  const [filter, setFilter] = useState("");
  const [limit, setLimit] = useState(100);
  const simple = !remove;
  const retained = plan.files.filter((file) => !excluded.has(file.path));
  const visible = retained.filter((file) =>
    file.path.toLowerCase().includes(filter.toLowerCase()),
  );
  const count = retained.filter((file) => !file.directory).length;
  return (
    <>
      <p className="blocked">
        <strong>Unencrypted ZIP.</strong> The archive may contain credentials,
        private files and Git history. Keep it in a trusted location.{" "}
        {remove
          ? "The project folder is deleted once the ZIP is verified; private files such as .env go into the ZIP so they are not lost."
          : "The original project stays in place."}{" "}
        The ZIP needs extra space, plus a temporary copy for verification.
      </p>
      <dl>
        <dt>Project</dt>
        <dd>
          <code>{plan.source}</code>
        </dd>
        <dt>Archive</dt>
        <dd>
          <code>{plan.destination}</code>
        </dd>
        {plan.git && (
          <>
            <dt>Git</dt>
            <dd>
              <code>{plan.git}</code>
            </dd>
          </>
        )}
        <dt>Expires</dt>
        <dd>{when(plan.expires)}</dd>
      </dl>
      {simple && plan.secrets?.length > 0 && (
        <p data-testid="archive-secrets">
          Left out: {plan.secrets.length} secret{" "}
          {plan.secrets.length === 1 ? "file" : "files"} (
          {plan.secrets.slice(0, 4).join(", ")}
          {plan.secrets.length > 4 ? ", …" : ""}). They stay in the project
          folder.
        </p>
      )}
      {simple && plan.optional.length > 0 && (
        <section className="inspection">
          <h3>Optional omissions · {excluded.size} selected</h3>
          <p>
            Check files to leave them out of the ZIP. They will stay on disk.
          </p>
          <div className="paths">
            {plan.optional.map((path) => (
              <label key={path}>
                <input
                  type="checkbox"
                  data-testid="archive-exclude"
                  checked={excluded.has(path)}
                  onChange={(e) => {
                    const next = new Set(excluded);
                    if (e.target.checked) next.add(path);
                    else next.delete(path);
                    setExcluded(next);
                  }}
                />
                <code>
                  <bdi>{path}</bdi>
                </code>
              </label>
            ))}
          </div>
        </section>
      )}
      <div className="bar">
        <strong>
          Retained · {count.toLocaleString()} files ·{" "}
          {retained.reduce((n, f) => n + f.bytes, 0).toLocaleString()} bytes
        </strong>
        <input
          type="search"
          placeholder="Filter retained paths"
          aria-label="Filter retained paths"
          value={filter}
          onChange={(e) => {
            setFilter(e.target.value);
            setLimit(100);
          }}
        />
      </div>
      <div className="paths" data-testid="archive-files">
        {visible.slice(0, limit).map((file) => (
          <div key={file.path}>
            <code>
              <bdi>{file.path}</bdi>
            </code>
            <span>
              {file.directory
                ? "Folder"
                : file.bytes.toLocaleString() + " bytes"}
            </span>
          </div>
        ))}
        {!visible.length && <p>No matching paths.</p>}
        {visible.length > limit && (
          <button onClick={() => setLimit(limit + 100)}>Show more paths</button>
        )}
      </div>
      <button
        data-testid="archive-apply"
        className="primary"
        onClick={() =>
          apply(simple ? [...excluded] : [])
        }
      >
        {remove ? "Archive and delete the folder" : "Create and verify ZIP"}
      </button>
    </>
  );
}

// The owner's archive (PA-I72): what goes in, what is left out and why, and
// whether the folder is deleted afterwards.
function ArchiveChoices({
  preview,
  clean,
  setClean,
  remove,
  setRemove,
  start,
}: {
  preview: ArchivePreview;
  clean: ArchiveClean;
  setClean: (c: ArchiveClean) => void;
  remove: boolean;
  setRemove: (r: boolean) => void;
  start?: () => void;
}) {
  const keep = preview.omitted.filter((o) => o.keep);
  const groups = new Map<string, string[]>();
  for (const o of preview.omitted)
    groups.set(o.reason, [...(groups.get(o.reason) ?? []), o.path]);
  const deep = clean === "squeaky";
  return (
    <>
      <p data-testid="archive-summary">
        <strong>
          {(preview.files - (deep ? preview.ignored : 0)).toLocaleString()}{" "}
          files ·{" "}
          {size(preview.bytes - (deep ? preview.ignored_bytes : 0))}
        </strong>{" "}
        go into the ZIP from <code>{preview.source}</code>.{" "}
        <small>
          Saved in <code>{preview.destination}</code>. The ZIP needs extra
          space, plus a temporary copy for verification.
        </small>
      </p>
      <fieldset className="archive-steps" data-testid="archive-steps">
        <legend>Leave out</legend>
        {(
          [
            [
              "squeaky",
              "Deep clean",
              preview.ignored
                ? `Also leaves out ${preview.ignored.toLocaleString()} ignored files such as logs (${size(preview.ignored_bytes)}).${remove ? " They go to the Recycle Bin." : ""}`
                : "Same as Clean for this project.",
            ],
            [
              "artifacts",
              "Clean",
              "Keeps logs and local data files.",
            ],
            [
              null,
              "Exact copy",
              "Every file and the Git history. Can fail on unusual repositories.",
            ],
          ] as [ArchiveClean, string, string][]
        ).map(([value, label, hint]) => (
          <label key={label}>
            <input
              type="radio"
              name="archive-clean"
              data-testid={"archive-clean-" + (value ?? "none")}
              checked={clean === value}
              onChange={() => setClean(value)}
            />
            <strong>{label}</strong> <small>{hint}</small>
          </label>
        ))}
        <label>
          <input
            type="checkbox"
            data-testid="archive-remove"
            checked={remove}
            disabled={!preview.removable && !!clean}
            onChange={(e) => setRemove(e.target.checked)}
          />
          <strong>Delete the project folder</strong>{" "}
          <small>
            {!preview.removable && clean
              ? "Not possible: some items below can't go into the ZIP."
              : "after the ZIP is checked against it."}
          </small>
        </label>
      </fieldset>
      {preview.history && (
        <p className="blocked" data-testid="archive-history-warning">
          {preview.history}
        </p>
      )}
      {preview.secrets.length > 0 && (
        <p data-testid="archive-private">
          {preview.secrets.length} private{" "}
          {preview.secrets.length === 1 ? "file" : "files"} (
          {preview.secrets.slice(0, 3).join(", ")}
          {preview.secrets.length > 3 ? ", …" : ""}) never go into the ZIP.{" "}
          {remove
            ? "They are kept beside it in a private folder."
            : "They stay in the project folder."}
        </p>
      )}
      {clean && preview.omitted.length > 0 && (
        <details className="exceptions" open={keep.length > 0}>
          <summary data-testid="archive-omitted">
            Left out: {preview.omitted.length.toLocaleString()} items
            {keep.length ? ` · ${keep.length} can't be packed` : ""}
          </summary>
          {[...groups].map(([reason, paths]) => (
            <div key={reason}>
              <strong>{reason}</strong>
              {paths.slice(0, 8).map((p) => (
                <div key={p}>
                  <code>
                    <bdi>{p}</bdi>
                  </code>
                </div>
              ))}
              {paths.length > 8 && <small>and {paths.length - 8} more</small>}
            </div>
          ))}
        </details>
      )}
      {clean && start && (
        <button data-testid="archive-apply" className="primary" onClick={start}>
          {remove ? "Archive and delete the folder" : "Create and verify ZIP"}
        </button>
      )}
    </>
  );
}

// Several projects archived from one dialog (PA-I72): the projects on the
// left, the selected project's choices on the right, then one button
// archives them one after another.
type BatchItem = {
  id: string;
  path: string;
  include: boolean;
  preview?: ArchivePreview;
  clean: ArchiveClean;
  remove: boolean;
  state: "loading" | "ready" | "running" | "done" | "kept" | "failed";
  message?: string;
  receipt?: ArchiveReceipt;
  inUse?: boolean;
};
type Outcome = {
  receipt: ArchiveReceipt;
  removed: boolean;
  left: string | null;
  kept: string | null;
  in_use: boolean;
};
function ArchiveBatch({
  items,
  close,
}: {
  items: { id: string; path: string }[];
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [list, setList] = useState<BatchItem[]>(() =>
    Array.from(new Map(items.map((i) => [i.id, i])).values()).map((i) => ({
      ...i,
      include: true,
      clean: "squeaky",
      remove: true,
      state: "loading",
    })),
  );
  const [chosen, choose] = useState(list[0]?.id);
  const [running, setRunning] = useState(false);
  const [stage, setStage] = useState("");
  const update = (id: string, change: Partial<BatchItem>) =>
    setList((old) => old.map((i) => (i.id === id ? { ...i, ...change } : i)));
  async function load(id: string) {
    update(id, { state: "loading", message: undefined });
    try {
      const preview = await invoke<ArchivePreview>("archive_preview", { id });
      update(id, {
        preview,
        state: "ready",
        remove: preview.removable && !preview.history,
      });
    } catch (e) {
      update(id, { state: "failed", message: String(e), include: false });
    }
  }
  useEffect(() => {
    dialog.current?.showModal();
    let live = true;
    const stop = listen<string>("archive-progress", ({ payload }) => {
      if (live) setStage(payload);
    });
    // One project at a time: the engine archives one at a time.
    void (async () => {
      for (const item of list) if (live) await load(item.id);
    })();
    return () => {
      live = false;
      void stop.then((f) => f()).catch(() => {});
    };
  }, []);
  async function run() {
    setRunning(true);
    for (const item of list) {
      const current = item;
      if (!current.include || current.state !== "ready") continue;
      choose(current.id);
      update(current.id, { state: "running" });
      try {
        const outcome = await invoke<Outcome>("archive_project", {
          id: current.id,
          clean: current.clean,
          remove: current.remove,
        });
        finish(current.id, outcome);
      } catch (e) {
        update(current.id, { state: "failed", message: String(e) });
      }
    }
    setStage("");
    setRunning(false);
  }
  function finish(id: string, outcome: Outcome) {
    update(id, {
      receipt: outcome.receipt,
      inUse: outcome.in_use,
      state: outcome.kept || outcome.left ? "kept" : "done",
      message: outcome.removed
        ? "Archived · folder deleted"
        : outcome.left
          ? "Archived · part of the folder is left at " + outcome.left
          : (outcome.kept ?? "Archived · folder kept"),
    });
  }
  async function deleteNow(item: BatchItem) {
    if (!item.receipt) return;
    setRunning(true);
    try {
      finish(
        item.id,
        await invoke<Outcome>("archive_delete", {
          id: item.id,
          archive: item.receipt.id,
        }),
      );
    } catch (e) {
      update(item.id, { message: String(e) });
    }
    setStage("");
    setRunning(false);
  }
  const item = list.find((i) => i.id === chosen);
  const ready = list.filter((i) => i.include && i.state === "ready");
  const label: Record<BatchItem["state"], string> = {
    loading: "Reading…",
    ready: "Ready",
    running: "Archiving…",
    done: "Archived",
    kept: "Archived",
    failed: "Failed",
  };
  return (
    <dialog
      ref={dialog}
      className="report archive archive-batch"
      data-testid="archive-batch"
      onCancel={(e) => {
        if (running) e.preventDefault();
      }}
      onClose={close}
    >
      <div className="bar">
        <h2>Archive {list.length} projects</h2>
        <button
          data-testid="archive-close"
          disabled={running}
          onClick={() => dialog.current?.close()}
        >
          <X />
          Close
        </button>
      </div>
      <div className="batch-panes">
        <ul className="batch-list" aria-label="Projects">
          {list.map((i) => (
            <li
              key={i.id}
              data-testid="batch-item"
              data-state={i.state}
              aria-current={i.id === chosen}
            >
              <input
                type="checkbox"
                data-testid="batch-include"
                aria-label={"Archive " + name(i.path)}
                checked={i.include}
                disabled={running || i.state !== "ready"}
                onChange={(e) => update(i.id, { include: e.target.checked })}
              />
              <button onClick={() => choose(i.id)} title={i.path}>
                <strong>
                  <bdi>{name(i.path)}</bdi>
                </strong>
                <small data-testid="batch-status">
                  {i.state === "ready" && !i.include ? "Skipped" : label[i.state]}
                  {i.state === "ready" &&
                    i.include &&
                    i.preview &&
                    " · " +
                      (i.clean === "squeaky"
                        ? "Deep clean"
                        : i.clean
                          ? "Clean"
                          : "Exact copy") +
                      (i.remove ? " · delete folder" : "")}
                </small>
              </button>
            </li>
          ))}
        </ul>
        <section className="batch-detail">
          {!item ? null : item.state === "loading" ? (
            <p role="status">Reading {name(item.path)}…</p>
          ) : item.preview && item.state === "ready" ? (
            <>
              <ArchiveChoices
                preview={item.preview}
                clean={item.clean}
                setClean={(clean) => update(item.id, { clean })}
                remove={item.remove}
                setRemove={(remove) => update(item.id, { remove })}
              />
              {list.length > 1 && (
                <button
                  data-testid="batch-same"
                  onClick={() =>
                    setList((old) =>
                      old.map((i) =>
                        i.state === "ready"
                          ? {
                              ...i,
                              clean: item.clean,
                              remove: item.remove && !!i.preview?.removable,
                            }
                          : i,
                      ),
                    )
                  }
                >
                  Use these choices for every project
                </button>
              )}
            </>
          ) : (
            <>
              <p>
                <code>{item.path}</code>
              </p>
              {item.message && (
                <p
                  role={item.state === "failed" ? "alert" : "status"}
                  data-testid="batch-message"
                >
                  {item.message}
                </p>
              )}
              {item.receipt && (
                <p data-testid="archive-receipt">
                  ZIP <code>{item.receipt.destination}</code> ·{" "}
                  {size(item.receipt.bytes)}
                </p>
              )}
              {item.inUse && (
                <button
                  data-testid="archive-delete-now"
                  disabled={running}
                  onClick={() => deleteNow(item)}
                >
                  Delete folder
                </button>
              )}
              {item.state === "failed" && (
                <button
                  data-testid="batch-retry"
                  disabled={running}
                  onClick={() => {
                    update(item.id, { include: true });
                    void load(item.id);
                  }}
                >
                  Try again
                </button>
              )}
            </>
          )}
        </section>
      </div>
      <div className="batch-actions">
        {stage && running && <small role="status">{stage}</small>}
        <button
          className="primary"
          data-testid="batch-archive-start"
          disabled={running || !ready.length}
          onClick={run}
        >
          Archive {ready.length} {ready.length === 1 ? "project" : "projects"}
        </button>
      </div>
    </dialog>
  );
}

function ArchiveDialog({
  id,
  close,
  queue,
  onCreated,
}: {
  id?: string;
  close: () => void;
  queue?: QueueReview;
  onCreated?: (id: string) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [plan, setPlan] = useState<ArchivePlan>();
  const [preview, setPreview] = useState<ArchivePreview>();
  // Batch archiving keeps exact copies; one project gets the owner's
  // archive: Deep clean, ZIP, delete the folder (PA-I72).
  const [clean, setClean] = useState<ArchiveClean>(queue ? null : "squeaky");
  const [remove, setRemove] = useState(!queue);
  const [exactError, setExactError] = useState("");
  const [query, setQuery] = useState("");
  const [incomplete, setIncomplete] = useState<string[]>([]);
  const [receipts, setReceipts] = useState<ArchiveReceipt[]>([]);
  const [space, setSpace] = useState<Readings>();
  const [confirm, setConfirm] = useState<ArchiveReceipt>();
  const [restored, setRestored] = useState<string>();
  const [removed, setRemoved] = useState("");
  const [inUse, setInUse] = useState("");
  async function deleteNow() {
    if (!id || !inUse || stage) return;
    setStage("Deleting the project folder…");
    try {
      const outcome = await invoke<{ removed: boolean; kept: string | null; in_use: boolean }>(
        "archive_delete",
        { id, archive: inUse },
      );
      setInUse(outcome.in_use ? inUse : "");
      setRemoved(outcome.removed ? "Project folder deleted." : (outcome.kept ?? ""));
      setStage("");
    } catch (e) {
      setRemoved(String(e));
      setInUse("");
      setStage("");
    }
  }
  const [stage, setStage] = useState(
    id ? "Inspecting project…" : "Reading archive history…",
  );
  const [canceling, setCanceling] = useState(false);
  const [error, setError] = useState("");
  const visible = receipts.filter((item) => matchesPath(query, item));
  const failed = (e: unknown) => {
    if (!receipts.length) queue?.failed(String(e));
    setError(String(e));
    setStage("");
  };
  useEffect(() => {
    dialog.current?.showModal();
    let live = true;
    const listener = listen<string>("archive-progress", ({ payload }) => {
      if (live) setStage((old) => (old ? payload || old : ""));
    });
    listener
      .then(async () => {
        if (!live) return;
        if (id && !queue) {
          const next = await invoke<ArchivePreview>("archive_preview", { id });
          setPreview(next);
          setRemove(next.removable && !next.history);
        } else if (id) {
          const next = await invoke<ArchivePlan>("archive_plan", { id });
          if (queue && next.source !== queue.path)
            throw new Error("Project path changed. Select the project again.");
          setPlan(next);
        } else {
          const history = await invoke<{
            receipts: ArchiveReceipt[];
            incomplete: string[];
          }>("archives");
          setReceipts(history.receipts);
          setIncomplete(history.incomplete);
        }
        setStage("");
      })
      .catch(failed);
    return () => {
      live = false;
      void listener.then((stop) => stop()).catch(() => {});
    };
  }, [id]);
  // The exact copy needs the full review; load it when chosen.
  useEffect(() => {
    if (!id || !preview || clean !== null || plan || stage || exactError)
      return;
    setStage("Reading every file…");
    invoke<ArchivePlan>("archive_plan", { id })
      .then((next) => {
        setPlan(next);
        setStage("");
      })
      .catch((e) => {
        setExactError(
          String(e) +
            " Choose Clean or Deep clean: they leave out what can't be packed.",
        );
        setStage("");
      });
  }, [clean, plan, stage, exactError, preview]);
  useEffect(() => {
    if (!plan || stage || error) return;
    const timer = setTimeout(
      () =>
        failed("Archive review expired. Review again before creating a ZIP."),
      Math.max(0, plan.expires * 1000 - Date.now()),
    );
    return () => clearTimeout(timer);
  }, [plan, stage, error]);

  async function apply(excluded: string[]) {
    if (!plan || stage || Date.now() >= plan.expires * 1000) return;
    if (remove && !queue) return archiveProject(null, true);
    setStage("Creating and verifying ZIP…");
    try {
      const before = await sampleSpace();
      const receipt = await invoke<ArchiveReceipt>("archive_apply", {
        id: plan.id,
        excluded,
      });
      setPlan(undefined);
      setPreview(undefined);
      setSpace({ before, after: await sampleSpace() });
      setReceipts([receipt]);
      onCreated?.(receipt.id);
      setStage("");
    } catch (e) {
      failed(e);
    }
  }
  async function archiveProject(clean: ArchiveClean, remove: boolean) {
    if (!id || stage) return;
    setStage("Creating and verifying ZIP…");
    try {
      const before = await sampleSpace();
      const outcome = await invoke<{
        receipt: ArchiveReceipt;
        removed: boolean;
        left: string | null;
        kept: string | null;
        in_use: boolean;
      }>("archive_project", { id, clean, remove });
      setInUse(outcome.in_use ? outcome.receipt.id : "");
      setPlan(undefined);
      setPreview(undefined);
      setSpace({ before, after: await sampleSpace() });
      setReceipts([outcome.receipt]);
      setRemoved(
        outcome.removed
          ? "Project folder deleted."
          : outcome.left
            ? "The ZIP is verified, but part of the project folder could not be deleted: " +
              outcome.left
            : (outcome.kept ?? ""),
      );
      onCreated?.(outcome.receipt.id);
      setStage("");
    } catch (e) {
      failed(e);
    }
  }
  async function restore() {
    if (!confirm || stage) return;
    setStage("Verifying and restoring archive…");
    try {
      const result = await invoke<ArchiveReceipt>("restore_archive", {
        id: confirm.id,
      });
      setRestored(
        result.restored.find((path) => !confirm.restored.includes(path)) ??
          result.restored.at(-1),
      );
      setReceipts((list) =>
        list.map((item) => (item.id === result.id ? result : item)),
      );
      setConfirm(undefined);
      setStage("");
    } catch (e) {
      failed(e);
    }
  }
  async function cancel() {
    setCanceling(true);
    try {
      await invoke("cancel_archive");
    } catch (e) {
      setCanceling(false);
      setError(String(e));
    }
  }
  return (
    <dialog
      ref={dialog}
      className="report archive"
      onClose={close}
      onCancel={(e) => {
        if (stage) e.preventDefault();
      }}
    >
      <div className="bar">
        <h2>
          {confirm
            ? "Restore a copy"
            : !id
              ? "Archive history"
              : receipts.length
                ? "Archive receipt"
                : "Review ZIP archive"}
        </h2>
        {queue && !queue.retry && (
          <>
            <small data-testid="queue-position">
              {queue.position} of {queue.total}
            </small>
            <button
              disabled={!!stage}
              data-testid="queue-end"
              onClick={queue.end}
            >
              End queue
            </button>
          </>
        )}
        <button disabled={!!stage} data-testid="archive-close" onClick={close}>
          {queue?.retry ? (
            "Back to results"
          ) : queue ? (
            receipts.length || error ? (
              "Next"
            ) : (
              "Skip"
            )
          ) : (
            <>
              <X />
              Close
            </>
          )}
        </button>
      </div>
      {error && <p role="alert">{error}</p>}
      {stage ? (
        <div className="job" role="status">
          <progress />
          {canceling ? "Canceling…" : stage}
          {(id || confirm) && (
            <button
              data-testid="archive-cancel"
              disabled={canceling}
              onClick={cancel}
            >
              Cancel
            </button>
          )}
        </div>
      ) : error ? null : preview ? (
        <>
          <ArchiveChoices
            preview={preview}
            clean={clean}
            setClean={(c) => {
              setClean(c);
              setExactError("");
            }}
            remove={remove}
            setRemove={setRemove}
            start={() => archiveProject(clean, remove)}
          />
          {clean === null && exactError && (
            <p role="alert">{exactError}</p>
          )}
          {clean === null && plan && (
            <ArchiveReview plan={plan} apply={apply} remove={remove} />
          )}
        </>
      ) : plan ? (
        <ArchiveReview plan={plan} apply={apply} remove={false} />
      ) : confirm ? (
        <>
          <p>
            Verify this ZIP and restore it into a new folder in Projectarium’s
            local storage? The original project and any previous restores stay
            unchanged.
          </p>
          <code>{confirm.destination}</code>
          <p>Review restored content before opening or running it.</p>
          <div className="bar">
            <button onClick={() => setConfirm(undefined)}>Back</button>
            <button
              data-testid="restore-confirm"
              className="primary"
              onClick={restore}
            >
              Restore to a new folder
            </button>
          </div>
        </>
      ) : (
        <>
          {removed && (
            <p role="status" data-testid="archive-removed">
              {removed}{" "}
              {inUse && (
                <button data-testid="archive-delete-now" onClick={deleteNow}>
                  Delete folder
                </button>
              )}
            </p>
          )}
          {restored && (
            <p role="status" data-testid="restore-result">
              Restored to <code>{restored}</code>
            </p>
          )}
          {incomplete.length > 0 && (
            <details
              open
              className="exceptions"
              data-testid="archive-incomplete"
            >
              <summary>
                Unverified or unfinished copies ({incomplete.length})
              </summary>
              <p>
                These locations may contain private data. Keep the originals and
                retry from the project or a verified archive.
              </p>
              {incomplete.map((path) => (
                <div key={path}>
                  <code>{path}</code>
                </div>
              ))}
            </details>
          )}
          {!id && <HistorySearch query={query} change={setQuery} />}
          {!visible.length && (
            <p>
              {receipts.length
                ? "No matching archives."
                : "No verified archives available."}
            </p>
          )}
          {visible.map((item) => (
            <section
              key={item.id}
              className="inspection"
              data-testid="archive-receipt"
            >
              <h3>{name(item.source)}</h3>
              {space && (
                <SpaceReceipt kind="archive" bytes={item.bytes} {...space} />
              )}
              <p>
                Verified at creation · {when(item.finished)} ·{" "}
                {item.bytes.toLocaleString()} ZIP bytes
              </p>
              <dl>
                <dt>Original</dt>
                <dd>
                  <code>{item.source}</code>
                </dd>
                <dt>ZIP</dt>
                <dd>
                  <code>{item.destination}</code>
                </dd>
              </dl>
              <details open={!!id}>
                <summary>Verification and copies</summary>
                <dl>
                  <dt>SHA-256</dt>
                  <dd>
                    <code>{item.sha256}</code>
                  </dd>
                  <dt>Archive ID</dt>
                  <dd>
                    <code>{item.id}</code>
                  </dd>
                  <dt>Omitted</dt>
                  <dd>
                    {item.excluded.length
                      ? item.excluded.map((path) => (
                          <div key={path}>
                            <code>{path}</code>
                          </div>
                        ))
                      : "None"}
                  </dd>
                  {item.restored.length > 0 && (
                    <>
                      <dt>Restored copies</dt>
                      <dd>
                        {item.restored.map((path) => (
                          <div key={path}>
                            <code>{path}</code>
                          </div>
                        ))}
                      </dd>
                    </>
                  )}
                </dl>
              </details>
              {!id && <OpenLocation item={item} />}
              <button
                data-testid="archive-restore"
                onClick={() => {
                  setConfirm(item);
                  setRestored(undefined);
                }}
              >
                Restore a copy…
              </button>
            </section>
          ))}
        </>
      )}
    </dialog>
  );
}

// One saved estimate and the scope it represents (PA-I68).
function SpaceEstimate({ estimate: e }: { estimate: Estimate }) {
  const when = e.checked
    ? " · saved " + new Date(e.checked * 1000).toLocaleDateString()
    : "";
  if (e.section === "blocked")
    return (
      <span className="space-estimate" data-testid="space-estimate" data-scope="blocked">
        Blocked{e.pending ? " · Changed" : ""}
      </span>
    );
  if (e.section === "empty")
    return (
      <span className="space-estimate" data-testid="space-estimate" data-scope="empty" data-bytes={0}>
        {e.scope} · nothing found{e.pending ? " · Changed" : ""}
      </span>
    );
  if (e.section === "unknown")
    return (
      <span className="space-estimate" data-testid="space-estimate" data-scope="unknown">
        Unknown{e.pending ? " · Changed" : ""}
      </span>
    );
  return (
    <span
      className="space-estimate"
      data-testid="space-estimate"
      data-scope={e.scope}
      data-bytes={e.bytes}
      title={
        (e.scope === "Deep clean"
          ? "From the last Deep clean review. Includes what Clean offers."
          : "Recognized build and dependency folders. Clean reviews them before anything is removed.") +
        when +
        (e.pending ? ". Changed since; checked at the next scan." : "")
      }
    >
      {e.scope} · {size(e.bytes ?? 0)}
      {e.pending && <em> · Changed</em>}
    </span>
  );
}

function App() {
  const [facets, setFacets] = useState(true);
  const [inspector, setInspector] = useState(true);
  const [size, setSize] = useState("M");
  const [roots, setRoots] = useState<State[]>([]);
  const [relink, setRelink] = useState<Relink>();
  const [root, setRoot] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [license, setLicense] = useState("");
  // Submodules belong to their parent repository; list them only on request.
  const [showSubmodules, setShowSubmodules] = useState(
    () => localStorage.getItem("showSubmodules") === "1",
  );
  const [options, setOptions] = useState<string[]>([]);

  const [results, setRows] = useState<Project[]>([]);
  const [libraryCount, setLibraryCount] = useState(0);
  const [rating, setRating] = useState("");
  const [preferences, setPreferences] = useState(loadPreferences);
  const [removal, setRemoval] = useState<{
    source?: { id: string; path: string };
    keepers: { id: string; path: string }[];
    preferred?: string;
  }>();
  const [settings, setSettings] = useState(false);
  const { months, workers } = preferences;
  const catalogRows = useRef<Promise<Project[]> | null>(null);
  type Checks = Record<string, Observation>;
  const [{ fresh, previous }, setChecks] = useState<{
    fresh: Checks;
    previous: Checks;
  }>({ fresh: {}, previous: {} });
  // During reconciliation, use the last observations only for continuity.
  // Coverage and action readiness always depend on the current pass.
  const observed = React.useMemo(() => {
    const merged = { ...previous, ...fresh };
    for (const row of results) if (row.stale) delete merged[row.candidate.id];
    return merged;
  }, [results, previous, fresh]);
  const rechecking = results.some(
    (r) => observed[r.candidate.id] && !fresh[r.candidate.id],
  );
  const [saved, setSaved] = useState<Record<string, string>>();
  const [choice, setChoice] = useState<KeeperChoice>();
  const keeperIds = React.useMemo(
    () => new Set(Object.values(saved ?? {})),
    [saved],
  );
  const [keeperVersion, reloadKeepers] = useState(0);
  const [finding, setFinding] = useState("");
  const [background, setBackground] = useState("");
  // Projects whose activity check failed in this session, with the reason.
  const [checkFailures, setCheckFailures] = useState<Record<string, string>>(
    {},
  );
  const previousPass = useRef(Promise.resolve());
  const [paused, setPaused] = useState(false);
  const reports = React.useMemo(
    () =>
      Object.fromEntries(
        Object.entries(observed).map(([id, o]) => [id, o.activity]),
      ),
    [observed],
  );
  const [batch, updateBatch] = useState<Batch>({});
  const [dropped, setDropped] = useState(0);
  const setBatch = (next: Batch) => {
    updateBatch(next);
    setDropped(0);
  };
  // One cleanup review: the projects, the scope shown, and each scope's
  // inspection once it is ready.
  const [cleanup, setCleanup] = useState<{
    targets: string[];
    queue?: string[];
    token: number;
    mode: Mode;
    results: Partial<Record<Mode, InspectionResult>>;
  }>();
  const [cleanupNotice, setCleanupNotice] = useState<{
    receipt: ActionReceipt;
    space?: Readings;
  }>();
  const inflight = useRef(new Map<string, Promise<InspectionResult>>());
  const speculative = useRef<number>();
  const warming = useRef<Promise<void>>();

  const [job, setJob] = useState("");
  const epoch = useRef(0);
  const [queue, setQueue] = useState<{ id: string; path: string }[]>();
  const [sort, setSort] = useState("priority");
  const [expanded, setExpanded] = useState(true);
  const [loadedQuery, setLoadedQuery] = useState("");
  const [version, bump] = useState(0);
  // Completed refreshes: background passes start over (saved results are
  // reused by the engine). `version` also moves while a scan lists projects.
  const [refreshes, setRefreshes] = useState(0);
  const [ready, setReady] = useState(false);
  const [rechecks, setRechecks] = useState(0);
  const [library, setLibrary] = useState<Project[]>();
  // Projects changed since their last check (PA-I66). Shown as changed and
  // checked at the next scheduled scan; earlier results stay visible.
  const [pendingIds, setPendingIds] = useState<Set<string>>(new Set());
  const [cleanupJobs, setCleanupJobs] = useState<CleanupJob[]>([]);
  const settledJobs = useRef(new Set<string>());
  const [pendingSync, syncPending] = useState(0);
  const [checkingPending, setCheckingPending] = useState(false);
  // Saved cleanup estimates (PA-I68). Reading them starts no review.
  const [potential, setPotential] =
    useState<Map<string, CleanupPotential>>();
  const [potentialVersion, reloadPotential] = useState(0);
  const confirmStarted = useRef(0);
  useEffect(() => {
    let live = true;
    invoke<Record<string, string>>("keepers")
      .then((map) => {
        if (live) setSaved(map);
      })
      .catch((e) => {
        if (live) {
          setSaved(undefined);
          setError(String(e));
        }
      });
    return () => {
      live = false;
    };
  }, [keeperVersion, version]);
  const queryKey = JSON.stringify([version, text, root, license]);
  const validWindow =
    Number.isInteger(+months) && +months >= 1 && +months <= 120;
  const matches = (row: Project, filter: string) =>
    matchesActivity(reports[row.candidate.id], filter);
  const comparing = finding === "duplicates";
  const browsingOlder = !finding && (rating === "older" || rating === "space");
  const browsingSpace = !finding && rating === "space";
  const olderOnly = comparing && rating === "older";
  const olderCount = results.filter(
    (row) => !row.stale && matches(row, "older"),
  ).length;
  const duplicates = React.useMemo(
    () => duplicateGroups(results, observed, false),
    [results, observed],
  );
  const output = useOutputSizes(library, refreshes, ready);
  const dropSizes = useRef(output.drop);
  dropSizes.current = output.drop;
  const baseGroups = React.useMemo(
    () => (olderOnly ? duplicateGroups(results, observed, true) : duplicates),
    [results, observed, olderOnly, duplicates],
  );
  const comparisons =
    output.ranked && comparing
      ? baseGroups
          .map((group) => ({
            ...group,
            items: [...group.items].sort(output.compare),
          }))
          .sort((a, b) => output.compare(a.items[0], b.items[0]))
      : baseGroups;
  const groups = React.useMemo(
    () => new Map(duplicates.map((g) => [g.key, g.items])),
    [duplicates],
  );
  const copyCount = duplicates.reduce((n, g) => n + g.total, 0);
  const showView = (next: string, filter = "") => {
    setFinding(next);
    setRating(filter);
    setBatch({});
    select("");
  };
  const notices: {
    priority: number;
    key: string;
    label: string;
    items: Project[];
  }[] = [];
  const noRemote: Project[] = [],
    local: Project[] = [],
    quiet: Project[] = [];
  for (const row of results) {
    const o = observed[row.candidate.id];
    if (!o || row.stale) continue;
    if (o.git.remote === "no_remote") noRemote.push(row);
    if (localWork(o)) local.push(row);
    if (matches(row, "quiet")) quiet.push(row);
  }
  for (const [key, items] of groups)
    if (items.length > 1) {
      const dirty = items.filter((r) => matches(r, "changes")).length;
      notices.push({
        key,
        priority: dirty ? 0 : 3,
        label:
          items.length +
          " share an origin · " +
          dirty +
          " with possible changes",
        items,
      });
    }
  const changed = local.filter((r) => matches(r, "changes"));
  if (changed.length)
    notices.push({
      key: "changes",
      priority: 0,
      label: changed.length + " with possible uncommitted changes",
      items: changed,
    });
  if (noRemote.length)
    notices.push({
      key: "no-remote",
      priority: 2,
      label: noRemote.length + " without a remote",
      items: noRemote,
    });
  if (local.length)
    notices.push({
      key: "local",
      priority: 1,
      label: local.length + " with local work signals",
      items: local,
    });
  if (quiet.length)
    notices.push({
      key: "quiet",
      priority: 4,
      label: quiet.length + " quiet",
      items: quiet,
    });
  const uncertain = results.filter(
    (r) =>
      !r.stale &&
      ["unknown", "no_origin", "local"].includes(
        observed[r.candidate.id]?.git.remote,
      ),
  );
  if (uncertain.length)
    notices.push({
      priority: 2,
      key: "uncertain",
      label: uncertain.length + " with local, missing or unclear origin",
      items: uncertain,
    });
  notices.sort(
    (a, b) =>
      (sort === "priority" ? a.priority - b.priority : 0) ||
      b.items.length - a.items.length ||
      a.priority - b.priority ||
      a.key.localeCompare(b.key),
  );
  const notice = notices.find((n) => n.key === finding);
  const rows = comparing
    ? comparisons.flatMap((g) => g.items)
    : (finding ? (notice?.items ?? []) : results).filter(
        (row) =>
          matches(row, rating) &&
          !((rating === "older" || rating === "space") && row.stale) &&
          (showSubmodules || row.candidate.kind !== "submodule"),
      );
  if (notice && notice.key !== "quiet")
    rows.sort(
      (a, b) => Number(matches(b, "changes")) - Number(matches(a, "changes")),
    );
  if (
    notice?.key === "quiet" ||
    (!comparing &&
      ["older", "space", "quiet", "low", "dormant"].includes(rating))
  ) {
    const age = (row: Project) =>
      ageSignal(reports[row.candidate.id]) ?? Infinity;
    rows.sort(
      (a, b) =>
        age(a) - age(b) || a.candidate.path.localeCompare(b.candidate.path),
    );
  }
  if (output.ranked && !comparing && !browsingSpace) rows.sort(output.compare);
  // Most space: one saved estimate per project, largest first.
  const estimates = new Map<string, Estimate>();
  if (browsingSpace) {
    for (const row of rows)
      estimates.set(
        row.candidate.id,
        spaceEstimate(
          potential?.get(row.candidate.id),
          output.reading(row.candidate.id),
          pendingIds.has(row.candidate.id),
        ),
      );
    const key = (row: Project) => ({
      estimate: estimates.get(row.candidate.id)!,
      age: ageSignal(reports[row.candidate.id]),
      path: row.candidate.path,
    });
    rows.sort((a, b) => compareSpace(key(a), key(b)));
  }
  const pendingCount = (library ?? []).filter(
    (row) => !row.stale && pendingIds.has(row.candidate.id),
  ).length;
  function signalLabel(row: Project) {
    const report = reports[row.candidate.id];
    if (!report) return "";
    const activity = lastSignal(report)
      ? date(lastSignal(report))
      : ageSignal(report)
        ? "Folder estimate · " + date(ageSignal(report))
        : "No dated signal";
    return (
      (pendingIds.has(row.candidate.id) ? "Changed · checked at next scan · " : "") +
      report.rating +
      (matches(row, "changes") ? " · Local changes?" : "") +
      " · " +
      activity
    );
  }
  // Compact state marks for a card (PA-I72): one colour band for the most
  // important state, and an icon with a hover label for each.
  function cardStates(row: Project) {
    const report = reports[row.candidate.id];
    const states: { key: string; label: string; Icon: typeof Moon }[] = [];
    if (cleaningIds.has(row.candidate.id))
      states.push({ key: "cleaning", label: "Cleanup queued or running", Icon: Eraser });
    if (matches(row, "changes"))
      states.push({ key: "changes", label: "Possible local changes", Icon: FilePen });
    if (pendingIds.has(row.candidate.id))
      states.push({ key: "pending", label: "Changed · checked again at the next scan", Icon: RefreshCw });
    const last = report && lastSignal(report);
    if (last && Date.now() / 1000 - last < 3 * 86400)
      states.push({ key: "recent", label: "Changed in the last 3 days · " + date(last), Icon: Zap });
    if (report?.rating === "dormant")
      states.push({ key: "dormant", label: "Dormant", Icon: Moon });
    return states;
  }
  function cardDate(row: Project) {
    const report = reports[row.candidate.id];
    if (!report) return "";
    const last = lastSignal(report) || ageSignal(report);
    return last ? date(last) : "";
  }
  const checkedCount = results.filter(
    (row) => !row.stale && fresh[row.candidate.id],
  ).length;
  const [selected, select] = useState("");
  const inspectorRef = useRef<HTMLElement>(null);
  const [details, setDetails] = useState<Map<string, Detail>>(new Map());
  const [progress, setProgress] = useState<Scan>();
  const [scanning, setScanning] = useState(false);
  const [catchingUp, setCatchingUp] = useState(false);
  const shownPercent = useRef(0);
  const [error, setError] = useState("");
  const [folders, setFolders] = useState(true);
  const [nested, setNested] = useState(true);
  const optionsDialog = useRef<HTMLDialogElement>(null);
  const [cleanupHistory, setCleanupHistory] = useState(false);
  const [archive, setArchive] = useState<{ id?: string }>();
  const forgetDialog = useRef<HTMLDialogElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const active = roots.find((s) => s.root.id === root);
  const singles = new Set(
    roots.filter((s) => s.root.single).map((s) => s.root.id),
  );
  const individual = (row: Project) =>
    singles.has(row.candidate.id) || row.roots.some((key) => singles.has(key));
  const busy = scanning || !!progress;
  const indexing = (() => {
    const all = (library ?? []).filter((row) => !row.stale);
    const checked = all.filter(
      (row) => fresh[row.candidate.id] || checkFailures[row.candidate.id],
    ).length;
    const scanning = !!progress;
    const found = progress?.counters.projects ?? 0;
    // While finding projects, estimate against the previous pass of the
    // same location; a first pass counts as half done until it finishes.
    const before = progress
      ? (roots.find((r) => r.root.id === progress.root)?.last.counters
          .projects ?? 0)
      : 0;
    const discovery: [number, number, number] = scanning
      ? before > 0
        ? [20, Math.min(found, before * 0.95), before]
        : [20, 1, 2]
      : [20, 1, 1];
    const computed = indexingPercent([
      discovery,
      [40, checked, all.length],
      [40, output.settled, output.sizable],
    ]);
    const problems: Problem[] = [];
    // Only outcomes that need attention: a pass that could not read part of
    // the location, or a location that is missing. "Stale" or "scanning"
    // means a pass did not finish (for example the app was closed); the
    // next start finishes it, so it is not a problem.
    for (const { root: r, last } of roots)
      if (
        (last.outcome === "partial" || last.outcome === "unavailable") &&
        progress?.root !== r.id
      )
        problems.push({
          key: "root" + r.id,
          text:
            name(r.path) +
            ": " +
            last.outcome +
            (last.message ? " · " + last.message : ""),
        });
    const named = new Map(
      (library ?? []).map((row) => [
        row.candidate.id,
        name(row.candidate.path),
      ]),
    );
    for (const [id, reason] of Object.entries(checkFailures))
      if (named.has(id))
        problems.push({
          key: "check" + id,
          text: named.get(id) + ": activity check failed · " + reason,
        });
    for (const [id, reason] of output.failed)
      if (named.has(id))
        problems.push({
          key: "size" + id,
          text: named.get(id) + ": size unavailable · " + reason,
        });
    const failedSizes = (library ?? []).filter((row) =>
      output.failed.has(row.candidate.id),
    ).length;
    // The ring never moves back during a pass: totals can grow as projects
    // are found or a size is rechecked. It starts over only after it showed
    // 100% and new work begins.
    const lastShown = shownPercent.current;
    const percent =
      lastShown === 100 || computed >= lastShown ? computed : lastShown;
    shownPercent.current = percent;
    const stage = scanning
      ? "Finding projects"
      : catchingUp
        ? "Looking for changes"
        : checked < all.length
          ? paused
            ? "Checks paused"
            : "Checking activity"
          : output.settled < output.sizable
            ? "Measuring build output"
            : "Up to date";
    // Always say what is left and what is being worked on, so a slow step
    // near the end does not look like a stall.
    const measuring = output.measuring
      .map((id) => named.get(id))
      .filter(Boolean);
    const lines = [
      ...(scanning
        ? [
            found +
              " projects found · " +
              (progress?.counters.dirs ?? 0) +
              " folders",
          ]
        : []),
      ...(checked < all.length
        ? [checked + " of " + all.length + " activity checks"]
        : []),
      output.settled -
        failedSizes +
        " of " +
        output.sizable +
        " sizes measured" +
        (failedSizes ? " · " + failedSizes + " unavailable" : ""),
      ...(measuring.length ? ["Measuring " + measuring.join(", ")] : []),
    ];
    const shown = active ?? roots.find((r) => !r.root.single);
    const counters = progress
      ? progress.counters
      : shown && !shown.root.single
        ? shown.last.counters
        : undefined;
    return { percent, problems, stage, lines, counters };
  })();
  const current = rows.find((p) => p.candidate.id === selected) ?? rows[0];
  const id = current?.candidate.id;
  // The project after `gone` in the list (or before it, at the end).
  function selectNext(gone: string) {
    const at = rows.findIndex((r) => r.candidate.id === gone);
    const next = rows[at + 1] ?? rows[at - 1];
    select(next && next.candidate.id !== gone ? next.candidate.id : "");
  }
  const p = current;
  const cached = details.get(id);
  const detail =
    cached && cached.project.candidate.path === p?.candidate.path
      ? cached
      : undefined;
  const resultsRef = useReadingPosition(
    JSON.stringify([text, root, license, finding, rating]),
    id,
    JSON.stringify(rows.map((r) => r.candidate.id)),
  );
  const related = (other: string) => {
    const a = fresh[id]?.git,
      b = fresh[other]?.git;
    return (
      id !== other &&
      !!a &&
      !!b &&
      ((!!a.origin && a.origin === b.origin) ||
        (a.remote === "local" && b.remote === "local"))
    );
  };
  const preferred = saved?.[observed[id]?.git.origin ?? ""];
  const peers = (row: Project) =>
    groups
      .get(observed[row.candidate.id]?.git.origin ?? "")
      ?.find(
        (r) =>
          r.candidate.kind === "git" &&
          r.candidate.id !== row.candidate.id &&
          r.candidate.group !== row.candidate.group,
      );
  const canDesignate = (row: Project) =>
    keeperIds.has(row.candidate.id) ||
    (row.candidate.kind === "git" && !!peers(row));
  function chooseKeeper(row: Project) {
    const { id, path } = row.candidate;
    const expected = saved?.[observed[id]?.git.origin ?? ""];
    setChoice({
      id,
      path,
      expected,
      clear: keeperIds.has(id),
      peer: peers(row)?.candidate.id,
      previous: results.find((r) => r.candidate.id === expected)?.candidate
        .path,
    });
  }
  const canCompare =
    p?.candidate.kind === "git" && Object.keys(fresh).some(related);
  async function startRemoval() {
    const source = { id, path: p.candidate.path };
    try {
      const library = await invoke<Project[]>("search", { q: {} });
      const keepers = library
        .filter(
          (r) =>
            !r.stale &&
            r.candidate.kind === "git" &&
            related(r.candidate.id) &&
            (!preferred || preferred === r.candidate.id),
        )
        .map((r) => ({ id: r.candidate.id, path: r.candidate.path }));
      if (!keepers.length)
        throw Error("No independent survivor available. Refresh first.");
      setRemoval({ source, keepers, preferred });
    } catch (e) {
      fail(e);
    }
  }
  useLayoutEffect(() => {
    inspectorRef.current?.scrollTo(0, 0);
  }, [id]);
  const invalidate = () => {
    epoch.current++;
    setChecks(({ fresh, previous }) => ({
      fresh: {},
      previous: { ...previous, ...fresh },
    }));
    setBackground("");
  };
  const refresh = () => {
    invalidate();
    bump((n) => n + 1);
    setRefreshes((n) => n + 1);
  };
  const fail = (e: unknown) => setError(String(e));
  const reset = () => {
    setFinding("");
    setBatch({});
    setRating("");
    setText("");

    setLicense("");
  };
  // Check these projects again now; earlier results stay visible meanwhile.
  function remeasure(ids: string[]) {
    if (!ids.length) return;
    setChecks(({ fresh, previous }) => {
      const next = { ...fresh };
      const moved = { ...previous };
      for (const id of ids)
        if (next[id]) {
          moved[id] = next[id];
          delete next[id];
        }
      return { fresh: next, previous: moved };
    });
    dropSizes.current(ids);
    setRechecks((n) => n + 1);
    setPendingIds((prev) => {
      const next = new Set(prev);
      for (const id of ids) next.delete(id);
      return next.size === prev.size ? prev : next;
    });
  }
  // Explicit request: handle changed projects now instead of at the next
  // scheduled scan.
  async function checkPendingNow() {
    setCheckingPending(true);
    try {
      const ids = await invoke<string[]>("check_pending");
      remeasure(ids);
      reloadPotential((n) => n + 1);
      syncPending((n) => n + 1);
    } catch (e) {
      fail(e);
    } finally {
      setCheckingPending(false);
    }
  }
  // After a cleanup: no immediate activity or size pass. Open drafts become
  // stale, the reviewed projects are marked changed for the next scan, and
  // displayed estimates come from what the backend saved from the receipt.
  function afterCleanup(ids: string[]) {
    epoch.current++;
    setPendingIds((prev) => new Set([...prev, ...ids]));
    bump((n) => n + 1);
    const since = Math.floor(confirmStarted.current / 1000);
    invoke<CleanupPotential[]>("cleanup_potential")
      .then((list) => {
        const saved = new Map(list.map((p) => [p.id, p]));
        setPotential(saved);
        reloadPotential((n) => n + 1);
        // Only estimates recorded since this confirmation replace a reading.
        output.assume(
          ids.flatMap((id) => {
            const p = saved.get(id);
            return typeof p?.clean === "number" &&
              (p.clean_checked ?? 0) >= since
              ? [[id, p.clean] as [string, number]]
              : [];
          }),
        );
      })
      .catch(() => undefined);
    syncPending((n) => n + 1);
  }
  useEffect(() => {
    invoke<CleanupJob[]>("cleanup_jobs").then(setCleanupJobs).catch(() => undefined);
    const stop = listen<CleanupJob[]>("cleanup-jobs", ({ payload }) =>
      setCleanupJobs(payload),
    );
    return () => {
      void stop.then((s) => s());
    };
  }, []);
  // A finished cleanup refreshes its projects once, and leaves the batch.
  useEffect(() => {
    for (const job of cleanupJobs) {
      if (job.state !== "done" && job.state !== "failed") continue;
      if (settledJobs.current.has(job.id)) continue;
      settledJobs.current.add(job.id);
      afterCleanup(job.projects.map(([id]) => id));
      const items = job.receipt?.items ?? [];
      const done = completedProjects(
        items.map((i) => i.entry),
        items,
      );
      if (done.size)
        updateBatch((current) =>
          Object.fromEntries(
            Object.entries(current).filter(([key]) => !done.has(key)),
          ),
        );
    }
  }, [cleanupJobs]);
  const cleaningIds = new Set(
    cleanupJobs
      .filter((j) => j.state === "queued" || j.state === "running")
      .flatMap((j) => j.projects.map(([id]) => id)),
  );
  async function reindex(id: string | null) {
    try {
      for (const r of id ? [id] : roots.map((s) => s.root.id))
        await invoke("reindex", { root: r });
    } catch (e) {
      fail(e);
    }
    await scan(id, true);
  }
  async function reindexProject(id: string) {
    try {
      await invoke("reindex", { project: id });
    } catch (e) {
      fail(e);
    }
    setChecks(({ fresh, previous }) => {
      const next = { ...fresh };
      delete next[id];
      return { fresh: next, previous };
    });
    dropSizes.current([id]);
    setRechecks((n) => n + 1);
  }
  async function scan(id: string | null, force = false) {
    invalidate();
    setError("");
    setScanning(true);
    try {
      await invoke("scan", { id, force });
    } catch (e) {
      fail(e);
    } finally {
      setScanning(false);
      setProgress(undefined);
      refresh();
    }
  }

  const selectable = rows.filter((r) => !r.stale);
  const bulk = selectable.filter((r) => !keeperIds.has(r.candidate.id));
  const { live: visible, removed } = reconcile(batch, rows);
  const ids = Object.keys(batch).filter(
    (key) => visible.get(key) === batch[key],
  );
  useLayoutEffect(() => {
    if (busy || loadedQuery !== queryKey || !removed.length) return;
    const next = { ...batch };
    for (const key of removed) delete next[key];
    updateBatch(next);
    setDropped((count) => count + removed.length);
  }, [batch, rows, busy, loadedQuery, queryKey]);
  const includesSingle = selectable.some(
    (row) => batch[row.candidate.id] && individual(row),
  );
  const locked = busy || !!job || loadedQuery !== queryKey;
  const refreshingScope = finding
    ? rechecking
    : !!rating && ids.some((key) => previous[key] && !fresh[key]);
  const batchLocked = locked || refreshingScope || !saved;
  const checkbox = (row: Project) => (
    <input
      type="checkbox"
      data-include={row.candidate.id}
      disabled={locked || row.stale}
      checked={!row.stale && batch[row.candidate.id] === row.candidate.path}
      title="Select project"
      aria-label={"Select " + row.candidate.path}
      onChange={(e) => {
        const next = { ...batch };
        if (e.target.checked) next[row.candidate.id] = row.candidate.path;
        else delete next[row.candidate.id];
        setBatch(next);
      }}
    />
  );

  useEffect(() => {
    // Checks run while a scan lists projects; saved results come back fast.
    if (!ready || (busy && !libraryCount) || !validWindow || paused) return;
    let live = true;
    const token = epoch.current;
    const active = () => live && epoch.current === token;
    const run = async () => {
      const all = (
        await (catalogRows.current ?? invoke<Project[]>("search", { q: {} }))
      ).filter((row) => !row.stale);
      const todo = all.filter((row) => !fresh[row.candidate.id]);
      // Recheck the user's shortlist first after a scan. A selection change
      // during the pass should not restart the background workers.
      if (Object.keys(batch).length)
        todo.sort(
          (a, b) =>
            Number(!!batch[b.candidate.id]) - Number(!!batch[a.candidate.id]),
        );
      let cursor = 0,
        done = all.length - todo.length;
      let pending: Record<string, Observation> = {};
      let failures: Record<string, string> = {};
      const flush = () => {
        if (!active()) return;
        const updates = pending;
        pending = {};
        const failed = failures;
        failures = {};
        if (Object.keys(updates).length || Object.keys(failed).length)
          setCheckFailures((prev) => {
            const next = { ...prev, ...failed };
            for (const id of Object.keys(updates)) delete next[id];
            return next;
          });
        if (Object.keys(updates).length)
          setChecks((prev) => ({
            ...prev,
            fresh: { ...prev.fresh, ...updates },
          }));
        setBackground("Checking " + done + " of " + all.length);
      };
      if (!todo.length) return;
      flush();
      const timer = setInterval(flush, 200);
      const worker = async () => {
        while (active() && cursor < todo.length) {
          const row = todo[cursor++];
          try {
            const o = await invoke<Observation>("observe", {
              id: row.candidate.id,
              months: Number(months),
            });
            if (active()) pending[o.id] = o;
          } catch (e) {
            // Leave unavailable projects unchecked, and say why.
            if (active()) failures[row.candidate.id] = String(e);
          }
          done++;
        }
      };
      try {
        await Promise.all(Array.from({ length: workers }, worker));
      } finally {
        clearInterval(timer);
        flush();
      }
    };
    const timer = setTimeout(() => {
      previousPass.current = previousPass.current
        .then(() => (active() ? run() : undefined))
        .catch((e) => {
          if (active()) fail(e);
        })
        .finally(() => {
          if (active()) {
            setChecks((prev) => ({ fresh: prev.fresh, previous: {} }));
            setBackground("");
          }
        });
    }, 500);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [ready, busy, version, months, paused, workers, rechecks]);
  useEffect(() => {
    setFinding((prev) => (prev === "duplicates" ? prev : ""));
    setBatch({});
  }, [text, license, root]);
  // Warm only an explicitly selected, settled checkout. Never walk a search
  // result list or replace a live draft to speculate about a later review.
  useEffect(() => {
    if (
      !id || selected !== id || !fresh[id] || fresh[id].protected ||
      individual(current) || current.stale || locked || cleanup || paused || !ready
    ) return;
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      await warming.current;
      for (const mode of ["squeaky", "artifacts"]) {
        if (cancelled || document.hidden || inflight.current.size) return;
        warming.current = invoke<void>("warm_cleanup", { id, mode })
          .catch(() => undefined);
        await warming.current;
      }
    }, 2000);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [id, selected, fresh[id], current?.stale, locked, cleanup, paused, ready]);
  async function inspection(
    mode: Mode,
    targets: string[],
    token: number,
    refresh = false,
  ): Promise<InspectionResult> {
    const key = token + "|" + mode + "|" + targets.join("\n");
    const running = inflight.current.get(key);
    if (running) return running;
    // The engine inspects one review at a time, so queue behind others.
    const earlier = [...inflight.current.values()];
    const run = (async () => {
      await Promise.allSettled(earlier);
      try {
        const { snapshot, ...options } = await invoke<CleanupDraft>(
          "cleanup_options",
          { ids: targets, mode, refresh },
        );
        return { snapshot, options };
      } catch (e) {
        // The fallback snapshot is bounded; larger selections report the error.
        if (targets.length > 32 || token !== epoch.current) throw e;
        const snapshot = await invoke<Plan>("preview", { ids: targets, mode });
        return { snapshot, failure: String(e) };
      }
    })();
    inflight.current.set(key, run);
    try {
      return await run;
    } finally {
      inflight.current.delete(key);
    }
  }
  async function inspect(
    mode: Mode,
    targets: string[],
    prior?: PriorOutput,
    queue?: string[],
  ) {
    const token = epoch.current;
    const same = (c?: { targets: string[]; token: number }) =>
      !!c && c.token === token && c.targets.join("\n") === targets.join("\n");
    setError("");
    clearTimeout(speculative.current);
    setCleanupNotice(undefined);
    // Open the dialog at once; it shows progress until the scope is ready.
    setCleanup((c) => ({
      targets,
      queue,
      token,
      mode,
      results: same(c) ? { ...c!.results, [mode]: undefined } : {},
    }));
    setJob(
      "Checking " +
        targets.length +
        (targets.length === 1 ? " project" : " projects"),
    );
    try {
      // A refresh meanwhile leaves the review stale; it offers Check again.
      const result = await inspection(mode, targets, token, !!prior);
      setCleanup((c) =>
        same(c)
          ? { ...c!, results: { ...c!.results, [mode]: { ...result, prior } } }
          : c,
      );
    } catch (e) {
      setCleanup((c) => (same(c) && c!.mode === mode ? undefined : c));
      fail(e);
      return;
    } finally {
      setJob("");
    }
  }
  // Delay the second scope so closing or confirming a quick review does
  // not enqueue another full inspection ahead of the next action.
  useEffect(() => {
    if (!cleanup) return;
    const { mode, targets, token, results } = cleanup;
    const other: Mode = mode === "artifacts" ? "squeaky" : "artifacts";
    if (
      !results[mode]?.options || results[mode]?.prior ||
      results[other] || targets.length > 8
    ) return;
    // Started at once so both totals show side by side (PA-I72).
    speculative.current = window.setTimeout(async () => {
      if (token !== epoch.current) return;
      try {
        const result = await inspection(other, targets, token);
        setCleanup((c) => c?.results === results && token === epoch.current
          ? { ...c, results: { ...results, [other]: result } }
          : c);
      } catch {
        // The other scope is inspected again if it is chosen.
      }
    }, 0);
    return () => clearTimeout(speculative.current);
  }, [cleanup]);
  // Both scopes' saved totals, so the review shows them side by side at
  // once; each is replaced by its list when that arrives.
  function savedTotal(mode: Mode): ScopeTotal | undefined {
    if (!cleanup) return undefined;
    let bytes = 0;
    for (const key of cleanup.targets) {
      const p = potential?.get(key);
      const value = mode === "squeaky" ? p?.deep : p?.clean;
      if (typeof value !== "number" || p?.pending) return undefined;
      bytes += value;
    }
    return { bytes, items: bytes ? 1 : 0, saved: true };
  }
  function pickScope(mode: Mode) {
    const c = cleanup;
    if (!c) return;
    if (c.results[mode]) {
      setCleanup({ ...c, mode });
      return;
    }
    const key = c.token + "|" + mode + "|" + c.targets.join("\n");
    if (inflight.current.has(key)) {
      // Already being measured; show progress until it arrives.
      setCleanup({ ...c, mode });
      return;
    }
    void inspect(mode, c.targets, undefined, c.queue);
  }
  useEffect(() => {
    const listener = listen<[number, number, string]>(
      "inspecting",
      ({ payload: [n, total, key] }) => {
        setJob((old) =>
          old
            ? "Inspecting " +
              n +
              " of " +
              total +
              " · " +
              name(batch[key] ?? current?.candidate.path ?? key)
            : "",
        );
      },
    );
    return () => {
      void listener.then((stop) => stop());
    };
  }, [batch, current]);
  useEffect(() => {
    let listed = 0,
      listedAt = 0;
    const listening = listen<Scan>("progress", ({ payload }) => {
      if (payload.outcome === "scanning") {
        setProgress(payload);
        // Show projects as the scan finds them, without restarting checks.
        const found = payload.counters.projects ?? 0;
        if (found > listed && Date.now() - listedAt > 1500) {
          listed = found;
          listedAt = Date.now();
          bump((n) => n + 1);
        }
      } else {
        listed = 0;
        setProgress(undefined);
        if (!payload.root && payload.message) fail(payload.message);
        refresh();
      }
    });
    const changes = listen<string[]>("analysis-changed", ({ payload }) => {
      // A scheduled or explicit pass found these projects changed: check
      // them again.
      remeasure(payload);
      syncPending((n) => n + 1);
    });
    // Display only: files changed inside these projects. Keep the earlier
    // results and mark them changed until the next scheduled scan; start
    // no activity or size check here.
    const pendingChanges = listen<string[]>(
      "analysis-pending",
      ({ payload }) => {
        setPendingIds((prev) => {
          const next = new Set(prev);
          for (const id of payload) next.add(id);
          return next.size === prev.size ? prev : next;
        });
      },
    );
    listening.then(() => invoke("watch")).catch(fail);
    // Startup: update only what changed while the app was closed. Saved
    // projects, checks and sizes are shown straight away.
    invoke<State[]>("roots")
      .then(async (list) => {
        if (!list.length) return;
        setCatchingUp(true);
        try {
          // A root scanned again refreshes the list through its progress
          // events. Changed projects are checked again without closing an
          // open review.
          const report = await invoke<{ changed: string[] }>("catch_up");
          if (report.changed.length) {
            remeasure(report.changed);
            bump((n) => n + 1);
          }
          syncPending((n) => n + 1);
        } catch (e) {
          fail(e);
        } finally {
          setCatchingUp(false);
        }
      })
      .catch(fail);
    function key(e: KeyboardEvent) {
      if (document.querySelector("dialog[open]")) return;
      if (e.ctrlKey && e.key === "b") {
        e.preventDefault();
        setFacets((open) => !open);
      }
      if (e.ctrlKey && e.key === "f") {
        e.preventDefault();
        search.current?.focus();
      }
    }
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("keydown", key);
      void listening.then((stop) => stop());
      void changes.then((stop) => stop());
      void pendingChanges.then((stop) => stop());
    };
  }, []);
  // The backend keeps the pending list across restarts and clears it after
  // a scheduled or explicit pass.
  useEffect(() => {
    if (!pendingSync) return;
    let live = true;
    invoke<{ id: string }[]>("pending_projects")
      .then((list) => {
        if (live) setPendingIds(new Set(list.map((p) => p.id)));
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [pendingSync, refreshes]);
  useEffect(() => {
    if (!browsingSpace && !potentialVersion) return;
    let live = true;
    invoke<CleanupPotential[]>("cleanup_potential")
      .then((list) => {
        if (live) setPotential(new Map(list.map((p) => [p.id, p])));
      })
      .catch(() => {
        if (live) setPotential(new Map());
      });
    return () => {
      live = false;
    };
  }, [browsingSpace, potentialVersion, refreshes, pendingSync]);
  useEffect(() => {
    let live = true;
    invoke<State[]>("roots")
      .then((list) => {
        if (live) {
          setRoots(list);
          setReady(true);
          setRoot((current) =>
            list.some((s) => s.root.id === current) ? current : null,
          );
        }
      })
      .catch(fail);
    catalogRows.current = invoke<Project[]>("search", { q: {} });
    catalogRows.current
      .then((list) => {
        if (live) {
          setLibrary(list);
          setLibraryCount(list.length);
          setOptions(Array.from(new Set(list.map((p) => p.license))).sort());
        }
      })
      .catch(fail);
    return () => {
      live = false;
    };
  }, [version]);
  useEffect(() => {
    let live = true;
    const timer = setTimeout(
      () => {
        const q = {
          text,
          root,
          license: license || null,
        };
        (!text && !root && !license && catalogRows.current
          ? catalogRows.current
          : invoke<Project[]>("search", { q })
        )
          .then((list) => {
            if (live) {
              setRows(list);
              setLoadedQuery(queryKey);
            }
          })
          .catch(fail);
      },
      text ? 80 : 0,
    );
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [version, text, root, license]);
  useEffect(() => {
    if (!id) return;
    let live = true;
    invoke<Detail>("detail", { id })
      .then((d) => {
        if (live && d.project.candidate.id === id)
          setDetails((prev) => {
            const next = new Map(prev);
            next.delete(id);
            if (next.size >= 8) next.delete(next.keys().next().value!);
            next.set(id, d);
            return next;
          });
      })
      .catch((e) => {
        if (!live) return;
        // Archived or removed meanwhile: move on to the next project
        // instead of reporting it (PA-I72).
        if (String(e).includes("Project unavailable")) {
          selectNext(id);
          return;
        }
        fail(e);
      });
    return () => {
      live = false;
    };
  }, [id, version]);

  async function choose(command: "add" | "add_project", startRoot?: string) {
    try {
      const r = await invoke<Root | null>(command, { startRoot });
      if (r) {
        setRoot(r.id);
        reset();
        refresh();
        await scan(r.id);
      }
    } catch (e) {
      fail(e);
    }
  }
  async function forget() {
    forgetDialog.current?.close();
    try {
      await invoke("forget", { id: root });
      setRoot(null);
      refresh();
    } catch (e) {
      fail(e);
    }
  }
  async function chooseRelink(id: string) {
    setError("");
    try {
      const review = await invoke<Relink | null>("review_relink", { id });
      if (review) setRelink(review);
    } catch (e) {
      fail(e);
    }
  }
  async function saveOptions() {
    if (!active || active.root.single) return;
    optionsDialog.current?.close();
    try {
      const updated = await invoke<Root>("root_options", {
        id: active.root.id,
        folders,
        nested,
      });
      refresh();
      await scan(updated.id);
    } catch (e) {
      fail(e);
    }
  }
  return (
    <>
      <header>
        <div className="brand">
          <FolderGit2 size={24} />
          <span>
            Projectarium
            {roots.length > 0 && (
              <small>{active ? name(active.root.path) : "All projects"}</small>
            )}
          </span>
        </div>
        {roots.length > 0 && (
          <>
            <button
              className="toggle"
              title="Filters panel (Ctrl+B)"
              aria-label="Filters panel"
              aria-pressed={facets}
              onClick={() => setFacets(!facets)}
            >
              <PanelLeft />
            </button>
            <div className="search">
              <Search />
              <input
                type="search"
                aria-label="Search projects"
                ref={search}
                value={text}
                placeholder="Search names, paths and READMEs"
                onChange={(e) => setText(e.target.value)}
              />
              <kbd>Ctrl F</kbd>
            </div>
            {!finding && !browsingOlder && (
              <div className="sizes" aria-label="Tile size">
                {["S", "M", "L"].map((s) => (
                  <button
                    key={s}
                    aria-label={"Tile size " + s}
                    aria-pressed={size === s}
                    onClick={() => setSize(s)}
                  >
                    {s}
                  </button>
                ))}
              </div>
            )}
            <button
              className="toggle"
              aria-label="Details panel"
              title="Details panel"
              aria-pressed={inspector}
              onClick={() => setInspector(!inspector)}
            >
              <PanelRight />
            </button>
          </>
        )}
        <button
          className="toggle"
          aria-label="Cleanup history"
          title="Cleanup history"
          data-testid="cleanup-history"
          onClick={() => setCleanupHistory(true)}
        >
          <Clock3 />
        </button>
        <button
          className="toggle"
          aria-label="Checkout history"
          title="Checkout history and recovery"
          data-testid="checkout-history"
          onClick={() => setRemoval({ keepers: [] })}
        >
          <History />
        </button>
        <button
          className="history"
          data-testid="archive-history"
          onClick={() => setArchive({})}
        >
          <Archive />
          Archive history
        </button>
      </header>
      <div className="workspace">
        <FolderMenu
          rows={rows}
          roots={roots}
          onOpen={(key) => {
            // Focus the project the menu is for; checked projects stay
            // checked.
            select(key);
            setInspector(true);
          }}
          scope={(key) =>
            ids.length > 1 && ids.includes(key) ? ids : [key]
          }
          onArchive={(keys) => {
            if (keys.length === 1) setArchive({ id: keys[0] });
            else
              setQueue(
                keys.map((key) => ({
                  id: key,
                  path:
                    rows.find((r) => r.candidate.id === key)?.candidate.path ??
                    "",
                })),
              );
          }}
          onClean={(keys, mode) => {
            // The details pane follows the project being cleaned, so the
            // review and the details never name different projects.
            if (keys.length === 1) {
              select(keys[0]);
              void inspect(mode, keys);
            } else void inspect(mode, keys, undefined, keys);
          }}
          cleanBlocked={(keys) => {
            for (const key of keys) {
              const row = rows.find((r) => r.candidate.id === key);
              if (!row) return "This project is no longer listed.";
              // A scan may run meanwhile: the review checks the project itself.
              if (job) return "Wait for the current task to finish.";
              if (row.stale) return "Refresh this location first.";
              if (individual(row) || observed[key]?.protected)
                return keys.length > 1
                  ? "A checked project is protected from cleanup."
                  : "This project is protected from cleanup.";
            }
            if (keys.length > 1 && batchLocked)
              return "Wait for checks of the checked projects to finish.";
            return undefined;
          }}
        />
        {facets && roots.length > 0 && (
          <aside>
            <div
              className="library-views"
              role="group"
              aria-label="Project views"
            >
              <button
                data-testid="all-projects"
                aria-pressed={!finding && !rating && !root && !text && !license}
                onClick={() => {
                  setRoot(null);
                  reset();
                  select("");
                }}
              >
                <Library /> All projects <span>{libraryCount}</span>
              </button>
              <button
                data-testid="older"
                aria-pressed={browsingOlder && !browsingSpace}
                onClick={() =>
                  showView("", browsingOlder && !browsingSpace ? "" : "older")
                }
              >
                <Clock3 /> Older projects <span>{olderCount}</span>
              </button>
              <button
                data-testid="most-space"
                aria-pressed={browsingSpace}
                title="Older projects with the largest saved cleanup estimates. Opening this starts no review."
                onClick={() => showView("", browsingSpace ? "" : "space")}
              >
                <HardDrive /> Most space <span>{olderCount}</span>
              </button>
              <button
                data-testid="duplicates"
                aria-pressed={comparing}
                title={
                  copyCount +
                  " checkouts across " +
                  duplicates.length +
                  " shared origins in these results"
                }
                onClick={() => showView(comparing ? "" : "duplicates")}
              >
                <Copy /> Duplicates <span>{copyCount}</span>
              </button>
              <button
                data-testid="archive-view"
                aria-pressed={finding === "archive"}
                title="ZIP files in the archive folder: browse, search and save single files"
                onClick={() => showView(finding === "archive" ? "" : "archive")}
              >
                <Archive /> Archive
              </button>
            </div>
            <IndexingPanel
              percent={indexing.percent}
              stage={indexing.stage}
              lines={indexing.lines}
              coverage={
                checkedCount +
                " of " +
                results.length +
                " checked" +
                (paused ? " · Paused" : "")
              }
              problems={indexing.problems}
              counters={indexing.counters}
              pending={{
                count: pendingCount,
                busy: checkingPending || busy,
                check: () => void checkPendingNow(),
              }}
            />
            <div className="bar">
              <b>Locations</b>
              <button
                aria-label="Add root"
                onClick={() => choose("add")}
                disabled={busy}
              >
                <Plus />
              </button>
            </div>
            <nav>
              {roots.map(({ root: r, last }) => (
                <div className="root-row" key={r.id}>
                  <button
                    data-location={r.id}
                    data-single={r.single}
                    title={r.path}
                    className={root === r.id ? "active" : ""}
                    onClick={() => setRoot(r.id)}
                  >
                    {r.single ? <Folder /> : <HardDrive />}
                    <span>
                      {name(r.path)}
                      <small>
                        {r.single ? "Single project" : "Root"} ·{" "}
                        {progress?.root === r.id ? "scanning" : last.outcome}
                      </small>
                    </span>
                    {last.outcome === "complete" ? <Check /> : <CircleAlert />}
                  </button>
                  {last.outcome !== "complete" && r.id !== root && (
                    <button
                      data-testid="retry-location"
                      className="retry-location"
                      disabled={busy}
                      aria-label={"Retry " + r.path}
                      title={"Retry " + r.path}
                      onClick={() => void scan(r.id)}
                    >
                      <RefreshCw /> Retry
                    </button>
                  )}
                </div>
              ))}
            </nav>
            <button
              className="outline"
              disabled={busy}
              onClick={() => choose("add")}
              title="Discover projects inside a folder"
            >
              <FolderPlus />
              Add root
            </button>
            <button
              className="outline"
              data-testid="add-project"
              disabled={busy}
              onClick={() => choose("add_project")}
              title="Catalog just this folder without Git or a README"
            >
              <Folder />
              Add project
            </button>
            <section>
              <div className="bar">
                <b>Filters</b>
                <button onClick={reset}>Reset</button>
              </div>
              <label>
                License
                <select
                  value={license}
                  onChange={(e) => setLicense(e.target.value)}
                >
                  <option value="">All licenses</option>
                  {Array.from(new Set([...options, license]))
                    .filter(Boolean)
                    .map((l) => (
                      <option key={l}>{l}</option>
                    ))}
                </select>
              </label>
              <label className="check">
                <input
                  type="checkbox"
                  data-testid="show-submodules"
                  checked={showSubmodules}
                  onChange={(e) => {
                    setShowSubmodules(e.target.checked);
                    localStorage.setItem(
                      "showSubmodules",
                      e.target.checked ? "1" : "0",
                    );
                  }}
                />
                Show submodules
              </label>
              <div className="quiet">
                {!comparing && (
                  <label>
                    Activity
                    <select
                      data-testid="activity-filter"
                      value={rating}
                      onChange={(e) => showView("", e.target.value)}
                    >
                      <option value="">All activity</option>
                      {Object.entries(activityFilters).map(([key, label]) => (
                        <option key={key} value={key}>
                          {label} (
                          {results.filter((row) => matches(row, key)).length})
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                <button
                  className="age-setting"
                  onClick={() => setSettings(true)}
                  title="Change the age threshold in Settings"
                >
                  <Settings /> Older after {months}{" "}
                  {months === 1 ? "month" : "months"}
                </button>
                {results.some((r) => r.stale) && (
                  <small>Stale projects need a refresh before checking.</small>
                )}
              </div>
            </section>
          </aside>
        )}
        <main>
          {relink && (
            <RelinkDialog
              review={relink}
              cancel={() => setRelink(undefined)}
              confirm={(updated) => {
                setRelink(undefined);
                setRoot(updated.id);
                reset();
                refresh();
                void scan(updated.id);
              }}
            />
          )}
          {/* The clean dialog shows its own progress; never twice. */}
          {job && !cleanup && (
            <div className="job" role="status">
              <progress />
              {job}
            </div>
          )}
          {cleanup &&
            (() => {
              const shown = cleanup.results[cleanup.mode];
              const totals = Object.fromEntries(
                (["artifacts", "squeaky"] as Mode[]).flatMap((m) => {
                  const r = cleanup.results[m];
                  const total = r ? scopeTotal(r) : savedTotal(m);
                  return total === undefined ? [] : [[m, total]];
                }),
              ) as Partial<Record<Mode, ScopeTotal>>;
              const other =
                cleanup.results[
                  cleanup.mode === "artifacts" ? "squeaky" : "artifacts"
                ]?.options?.entries;
              const close = () => setCleanup(undefined);
              if (!shown)
                return (
                  <CleanupLoading
                    key={"loading-" + cleanup.token}
                    mode={cleanup.mode}
                    paths={cleanup.targets.map(
                      (key) =>
                        visible.get(key) ??
                        batch[key] ??
                        rows.find((r) => r.candidate.id === key)?.candidate
                          .path ??
                        key,
                    )}
                    progress={job}
                    totals={totals}
                    pick={pickScope}
                    close={close}
                  />
                );
              return (
                <Cleanup
                  key={
                    shown.options?.operation_id ?? shown.snapshot.operation_id
                  }
                  result={shown}
                  totals={totals}
                  other={other}
                  checking={!!job || busy}
                  scopeChanged={
                    !!cleanup.queue &&
                    shown.snapshot.projects.some(
                      (p) =>
                        batch[p.id] !== p.path || visible.get(p.id) !== p.path,
                    )
                  }
                  completed={(done) => {
                    if (!cleanup.queue || !done.size) return;
                    updateBatch((current) =>
                      Object.fromEntries(
                        Object.entries(current).filter(
                          ([key]) => !done.has(key),
                        ),
                      ),
                    );
                  }}
                  retry={(prior) =>
                    void inspect(
                      cleanup.mode,
                      cleanup.targets,
                      prior,
                      cleanup.queue,
                    )
                  }
                  switchMode={pickScope}
                  idle={async () => {
                    confirmStarted.current = Date.now();
                    clearTimeout(speculative.current);
                    await Promise.allSettled([...inflight.current.values()]);
                  }}
                  done={(receipt, space) => {
                    setCleanup(undefined);
                    setCleanupNotice({ receipt, space });
                  }}
                  queued={() => setCleanup(undefined)}
                  stale={cleanup.token !== epoch.current}
                  close={close}
                  refresh={() => afterCleanup(cleanup.targets)}
                />
              );
            })()}
          <div className="corner">
            <UpdateNotice />
            <CleanupQueue
              jobs={cleanupJobs}
              details={(job) =>
                job.receipt &&
                setCleanupNotice({ receipt: job.receipt, space: job.space ?? undefined })
              }
              dismiss={(id) => void invoke("dismiss_cleanup_job", { id: id ?? null })}
            />
            {cleanupNotice && (
              <CleanupNotice
                receipt={cleanupNotice.receipt}
                space={cleanupNotice.space}
                dismiss={() => setCleanupNotice(undefined)}
              />
            )}
          </div>
          {error && (
            <div role="alert">
              {error}
              <button aria-label="Dismiss" onClick={() => setError("")}>
                <X />
              </button>
            </div>
          )}
          {active && (
            <div className="location">
              <span>
                {active.root.path}
                <small>
                  {active.root.single
                    ? "Single project · No nested discovery"
                    : [
                        active.root.folders
                          ? "Folder projects included"
                          : "Git only",
                        active.root.nested
                          ? "Nested enabled"
                          : "Nested disabled",
                      ].join(" · ")}{" "}
                  · {active.last.outcome} {active.last.message}
                </small>
              </span>
              {active.last.outcome !== "complete" && (
                <button disabled={busy} onClick={() => scan(root)}>
                  Retry
                </button>
              )}
              {active.root.single ? (
                <button
                  data-testid="relink-project"
                  disabled={busy}
                  onClick={() => chooseRelink(active.root.id)}
                >
                  Relink
                </button>
              ) : (
                <button
                  data-testid="root-options"
                  disabled={busy}
                  onClick={() => {
                    setFolders(active.root.folders);
                    setNested(active.root.nested);
                    optionsDialog.current?.showModal();
                  }}
                >
                  Root settings
                </button>
              )}
              <button
                data-testid={
                  active.root.single ? "forget-project" : "forget-root"
                }
                disabled={busy}
                onClick={() => forgetDialog.current?.showModal()}
              >
                {active.root.single ? "Forget project" : "Forget root"}
              </button>
            </div>
          )}
          {!roots.length ? (
            <div className="empty">
              <Layers size={42} />
              <h1>
                {ready ? "Add your first project folder" : "Opening library…"}
              </h1>
              <p>
                Add a root to discover Git projects inside it, or add one
                non-Git folder as a project. No README required.
              </p>
              <div className="add-locations">
                <button
                  className="primary"
                  onClick={() => choose("add")}
                  disabled={!ready || busy}
                >
                  <FolderPlus />
                  Add a root
                </button>
                <button
                  data-testid="add-project-empty"
                  onClick={() => choose("add_project")}
                  disabled={!ready || busy}
                >
                  <Folder />
                  Add project
                </button>
              </div>
            </div>
          ) : finding === "archive" ? (
            <ArchiveShelf />
          ) : (
            <div className="columns">
              <section className="results" ref={resultsRef}>
                {" "}
                {(comparing || browsingOlder) && (
                  <div className="library-title">
                    <div>
                      <h2>
                        {comparing
                          ? "Duplicates"
                          : browsingSpace
                            ? "Most space"
                            : "Older projects"}
                      </h2>
                      <span>
                        {comparing
                          ? rows.length +
                            (rows.length === 1
                              ? " checkout · "
                              : " checkouts · ") +
                            comparisons.length +
                            (comparisons.length === 1 ? " origin" : " origins")
                          : rows.length +
                            (rows.length === 1 ? " project" : " projects") +
                            (browsingSpace
                              ? " · Largest estimate first · Up to " +
                                bytesLabel(spaceTotal([...estimates.values()]))
                              : output.ranked
                                ? " · Largest output first"
                                : " · Oldest first")}
                      </span>
                    </div>
                    {comparing ? (
                      <button
                        data-testid="older-only"
                        aria-pressed={olderOnly}
                        onClick={() =>
                          showView("duplicates", olderOnly ? "" : "older")
                        }
                      >
                        <Clock3 />
                        Older only
                      </button>
                    ) : (
                      <button
                        onClick={() => setSettings(true)}
                        title="Change age threshold"
                      >
                        <Clock3 />
                        {months}+ {months === 1 ? "month" : "months"}
                      </button>
                    )}
                    <small>
                      {browsingSpace
                        ? "Saved estimates, one scope per project: Deep clean includes Clean, so they are never added. Every cleanup is reviewed and checked again."
                        : output.ranked
                        ? "Apparent build folder sizes include protected files. No savings assumed."
                        : comparing
                          ? "Shared origins in these results. Contents may differ."
                          : "Latest write or commit, oldest first. Folder dates are estimates."}
                    </small>
                  </div>
                )}
                <div className="review selection">
                  <button
                    data-testid="select-all"
                    disabled={
                      locked ||
                      !saved ||
                      !bulk.length ||
                      bulk.every((r) => batch[r.candidate.id])
                    }
                    onClick={() => {
                      setBatch(
                        Object.fromEntries(
                          bulk.map((r) => [r.candidate.id, r.candidate.path]),
                        ),
                      );
                    }}
                  >
                    Select all ({bulk.length})
                  </button>
                  {!browsingSpace && output.controls(rows)}
                  {/* One reserved slot for background status, so checks and
                      sizing never rewrap this bar and move the list. */}
                  <span className="background-status">
                    {rechecking && paused ? (
                      <button
                        data-testid="resume-checks-results"
                        onClick={() => setPaused(false)}
                      >
                        Resume checks
                      </button>
                    ) : rechecking ? (
                      <small title="Rechecking previous results…">
                        Rechecking…
                      </small>
                    ) : output.sizing ? (
                      <small data-testid="sizing" aria-live="polite">
                        Sizing {output.progress}
                      </small>
                    ) : null}
                  </span>
                  {!!dropped && (
                    <button
                      className="selection-change"
                      data-testid="selection-change"
                      aria-live="polite"
                      onClick={() => setDropped(0)}
                    >
                      {dropped} {dropped === 1 ? "selection" : "selections"}{" "}
                      removed · Changed, unavailable or outside results ×
                    </button>
                  )}
                  {ids.length > 0 ? (
                    <>
                      <span data-testid="selected-count">
                        {ids.length} selected
                      </span>
                      <button disabled={!!job} onClick={() => setBatch({})}>
                        Clear
                      </button>
                      {!includesSingle && (
                        <button
                          data-testid="batch-cleanup"
                          disabled={batchLocked || !ids.length}
                          onClick={() =>
                            inspect("artifacts", ids, undefined, ids)
                          }
                        >
                          Clean…
                        </button>
                      )}
                      <button
                        data-testid="batch-archive"
                        disabled={batchLocked}
                        onClick={() =>
                          setQueue(
                            ids.map((key) => ({ id: key, path: batch[key] })),
                          )
                        }
                      >
                        <Archive />
                        Archive {ids.length}…
                      </button>
                    </>
                  ) : (
                    <small>
                      {active?.root.single
                        ? "Select this project to review an archive"
                        : bulk.length < selectable.length
                          ? "Keepers excluded from bulk selection"
                          : rows.length > selectable.length
                            ? "Stale projects excluded"
                            : "Select projects to clean or archive"}
                    </small>
                  )}
                </div>
                {!locked &&
                !results.length &&
                active &&
                !active.root.single &&
                !text &&
                !license &&
                !finding &&
                !rating ? (
                  <div className="library-empty">
                    {active.last.outcome === "complete" ? (
                      <>
                        <Folder />
                        <h3>
                          {active.root.folders
                            ? "No projects found"
                            : "No Git projects found"}
                        </h3>
                        <p>
                          Add a single non-Git folder here without changing how
                          this root is scanned.
                        </p>
                        <button
                          data-testid="add-from-root"
                          onClick={() => choose("add_project", active.root.id)}
                        >
                          <FolderPlus /> Add project
                        </button>
                      </>
                    ) : (
                      <>
                        <CircleAlert />
                        <h3>Scan incomplete</h3>
                        <p>Check the location and choose Retry above.</p>
                      </>
                    )}
                  </div>
                ) : browsingSpace && !potential ? (
                  <div className="library-empty" data-testid="space-loading">
                    <HardDrive />
                    <h3>Reading saved estimates…</h3>
                  </div>
                ) : (comparing || browsingOlder) && !rows.length ? (
                  <div className="library-empty">
                    {comparing ? <Copy /> : <Clock3 />}
                    <h3>
                      {busy || background
                        ? "Checking projects…"
                        : olderOnly
                          ? "No older copies found"
                          : comparing
                            ? "No shared origins found"
                            : "No older projects found"}
                    </h3>
                    <p>
                      {comparing
                        ? "A group needs two checked projects with the same origin in these results."
                        : results.length
                          ? "Only dated projects beyond the age threshold appear here."
                          : "No projects match the current search or location."}{" "}
                      {checkedCount < results.length &&
                        "Some projects are still unchecked."}
                    </p>
                    <button
                      data-testid={browsingOlder ? "clear-age" : undefined}
                      onClick={() =>
                        olderOnly ? showView("duplicates") : showView("")
                      }
                    >
                      {olderOnly
                        ? "Show all copies"
                        : browsingOlder
                          ? "Clear age filter"
                          : "Back to grid"}
                    </button>
                  </div>
                ) : comparing ? (
                  <DuplicateList
                    groups={comparisons}
                    outputLabel={output.label}
                    keeperIds={keeperIds}
                    canDesignate={canDesignate}
                    onChoose={chooseKeeper}
                    observed={observed}
                    selected={id}
                    batch={batch}
                    locked={locked || !saved}
                    checkbox={checkbox}
                    onOpen={(row) => {
                      select(row.candidate.id);
                      setInspector(true);
                    }}
                    onGroup={(members) => {
                      if (locked) return;
                      const next = { ...batch };
                      const remove = members.every(
                        (r) => batch[r.candidate.id],
                      );
                      for (const r of members) {
                        if (remove) delete next[r.candidate.id];
                        else if (visible.has(r.candidate.id))
                          next[r.candidate.id] = r.candidate.path;
                      }
                      setBatch(next);
                    }}
                  />
                ) : browsingOlder ? (
                  <div
                    className="age-list"
                    data-testid={browsingSpace ? "space-list" : undefined}
                  >
                    {rows.map((row, index) => {
                      const key = row.candidate.id;
                      const item = observed[key];
                      const a = item.activity;
                      const latest = ageSignal(a);
                      const copies = groups.get(item.git.origin ?? "");
                      const est = estimates.get(key);
                      const section =
                        est &&
                        est.section !==
                          estimates.get(rows[index - 1]?.candidate.id ?? "")
                            ?.section &&
                        est.section !== "ranked"
                          ? est.section
                          : undefined;
                      return (
                        <React.Fragment key={key}>
                        {section && (
                          <h3
                            className="space-section"
                            data-testid={"space-section-" + section}
                          >
                            {section === "blocked"
                              ? "Blocked · a saved Deep clean review offered nothing"
                              : section === "empty"
                                ? "Nothing found to reclaim"
                                : "No saved estimate yet · measured at the next scan or review"}
                          </h3>
                        )}
                        <div
                          className="age-row"
                          data-folder-id={key}
                          data-space={est?.section}
                          data-pending={pendingIds.has(key) || undefined}
                        >
                          {checkbox(row)}
                          <button
                            className="card"
                            data-checkout={key}
                            aria-pressed={id === key}
                            onClick={() => {
                              select(key);
                              setInspector(true);
                            }}
                            title={row.candidate.path}
                          >
                            <span className="age-name">
                              <strong>{name(row.candidate.path)}</strong>
                              {keeperIds.has(key) && (
                                <span className="keeper-tag">Keeper</span>
                              )}
                              {item.protected && (
                                <ShieldCheck aria-label="Protected" />
                              )}
                              {localWork(item) && (
                                <em>
                                  {matches(row, "changes")
                                    ? "Changes"
                                    : item.git.stashes
                                      ? "Stash"
                                      : item.git.local_commits
                                        ? "Local commits"
                                        : "No upstream"}
                                </em>
                              )}
                            </span>
                            <span className="age-date">
                              {est ? (
                                <SpaceEstimate estimate={est} />
                              ) : (
                                (output.label(key) ?? activityAge(a))
                              )}
                            </span>
                            <span className="age-path">
                              {row.candidate.path}
                            </span>
                            <span className="age-source">
                              {pendingIds.has(key) && (
                                <em data-testid="pending-mark">
                                  Changed · checked at next scan ·{" "}
                                </em>
                              )}
                              {!lastSignal(a)
                                ? "Folder estimate"
                                : latest === a.last_write
                                  ? "Write"
                                  : "Commit"}{" "}
                              · {date(latest)}
                            </span>
                          </button>
                          {copies && (
                            <button
                              className="age-compare"
                              data-testid="older-compare"
                              title="Compare all matching checkouts"
                              onClick={() => {
                                showView(item.git.origin!);
                                select(key);
                              }}
                            >
                              <Copy />
                              {copies.length} copies
                            </button>
                          )}
                        </div>
                        </React.Fragment>
                      );
                    })}
                  </div>
                ) : notice ? (
                  <div className="comparison">
                    <div className="bar">
                      <b>{notice.label}</b>
                      <button
                        onClick={() => {
                          setFinding("");
                          setBatch({});
                        }}
                      >
                        Back to grid
                      </button>
                    </div>
                    <p>
                      Compare observed file writes and local commits. Copies can
                      change dates. Shared origins do not prove identical
                      contents.
                    </p>
                    {rows.map((row) => {
                      const item = observed[row.candidate.id];
                      return (
                        <div
                          className="compare-row"
                          data-folder-id={item.id}
                          key={item.id}
                        >
                          {checkbox(row)}
                          <button
                            data-testid="compare-copy"
                            aria-pressed={id === item.id}
                            onClick={() => {
                              select(item.id);
                              setInspector(true);
                            }}
                          >
                            <strong>
                              <bdi>{name(row.candidate.path)}</bdi>{" "}
                              {keeperIds.has(item.id) && (
                                <span className="keeper-tag">Keeper</span>
                              )}
                            </strong>
                            {output.label(item.id)}
                            <code>
                              <bdi>{row.candidate.path}</bdi>
                            </code>
                            <span>
                              Last write · {date(item.activity.last_write)}
                            </span>
                            <span>
                              Last commit · {date(item.activity.last_commit)}
                            </span>
                            <span
                              className={
                                matches(row, "changes") ? "attention" : ""
                              }
                            >
                              {item.git.remote === "not_applicable"
                                ? "Folder project"
                                : workLabel(item.activity)}
                              {item.protected ? " · Protected" : ""}
                              {!!item.git.stashes &&
                                " · Stashes " + item.git.stashes}
                              {!!item.git.local_commits &&
                                " · Local commits " + item.git.local_commits}
                              {!!item.git.missing_upstream &&
                                " · Missing upstreams " +
                                  item.git.missing_upstream}
                            </span>
                          </button>
                        </div>
                      );
                    })}
                  </div>
                ) : (
                  <div className={"list size" + size}>
                    {rows.map((row) => (
                      <div
                        className="choice"
                        data-folder-id={row.candidate.id}
                        key={row.candidate.id}
                      >
                        {checkbox(row)}
                        <button
                          className="card"
                          data-state={cardStates(row)[0]?.key}
                          data-checkout={row.candidate.id}
                          data-pending={
                            pendingIds.has(row.candidate.id) || undefined
                          }
                          aria-pressed={row.candidate.id === id}
                          key={row.candidate.id}
                          title={row.candidate.path}
                          onClick={() => select(row.candidate.id)}
                          onDoubleClick={() => setInspector(true)}
                        >
                          <ProjectTile project={row} />
                          <span className="size-slot">
                            {output.label(row.candidate.id)}
                          </span>
                          {keeperIds.has(row.candidate.id) && (
                            <span className="keeper-tag">Keeper</span>
                          )}
                          <strong>{name(row.candidate.path)}</strong>
                          <span className="meta">
                            {row.stale && <em>Stale · </em>}
                            {kind(row)}
                          </span>
                          <span
                            className="signal"
                            title={signalLabel(row)}
                            data-rating={reports[row.candidate.id]?.rating}
                          >
                            {cardStates(row).map(({ key, label, Icon }) => (
                              <span
                                key={key}
                                className="state-mark"
                                data-mark={key}
                                title={label}
                                aria-label={label}
                              >
                                <Icon aria-hidden />
                              </span>
                            ))}
                            {cardDate(row)}
                          </span>
                          {text && (
                            <span className="snippet">
                              {row.snippet || row.title || row.candidate.path}
                            </span>
                          )}
                        </button>
                        {groups.has(
                          observed[row.candidate.id]?.git.origin ?? "",
                        ) && (
                          <button
                            className="copy-count"
                            data-testid="compare-badge"
                            title="Compare checkouts with this origin"
                            aria-label={
                              "Compare copies of " + name(row.candidate.path)
                            }
                            onClick={() => {
                              showView(observed[row.candidate.id].git.origin!);
                              select(row.candidate.id);
                            }}
                          >
                            <Copy />
                            {
                              groups.get(
                                observed[row.candidate.id].git.origin ?? "",
                              )?.length
                            }
                          </button>
                        )}
                      </div>
                    ))}
                    {!rows.length && (
                      <p>
                        {busy ? "Refreshing library…" : "No matching projects."}
                      </p>
                    )}
                  </div>
                )}
              </section>
              {inspector && (
                <div className="inspector">
                  <section className="observations" aria-label="Observations">
                    <div className="review">
                      <button
                        className="toggle-list"
                        aria-expanded={expanded}
                        onClick={() => setExpanded(!expanded)}
                      >
                        {expanded ? "▾" : "▸"} Observations ({notices.length})
                      </button>
                      <select
                        aria-label="Rank observations"
                        value={sort}
                        onChange={(e) => setSort(e.target.value)}
                      >
                        <option value="priority">Priority</option>
                        <option value="count">Most projects</option>
                      </select>
                      <small className="coverage">
                        {busy
                          ? "Refreshing catalog"
                          : background ||
                            checkedCount + " of " + results.length + " checked"}
                      </small>
                      <span className="check-action">
                        {background ? (
                          <button
                            data-testid="pause-checks"
                            onClick={() => {
                              setPaused(true);
                              setBackground("");
                            }}
                          >
                            Pause
                          </button>
                        ) : paused ? (
                          <button
                            data-testid="resume-checks"
                            onClick={() => setPaused(false)}
                          >
                            Resume checks
                          </button>
                        ) : null}
                      </span>
                    </div>
                    {expanded && (
                      <div className="ranked reserved">
                        {!notices.length && (
                          <small className="ranked-empty">
                            {checkedCount < results.length
                              ? "Observations appear as projects are checked."
                              : "Nothing needs attention."}
                          </small>
                        )}
                        {notices.map((n) => (
                          <button
                            key={n.key}
                            aria-pressed={finding === n.key}
                            data-priority={n.priority}
                            data-testid={
                              groups.has(n.key)
                                ? "origin-notice"
                                : "notice-" + n.key
                            }
                            onClick={() => {
                              showView(finding === n.key ? "" : n.key);
                              setInspector(true);
                            }}
                          >
                            <b>
                              {
                                [
                                  "Changes",
                                  "Local work",
                                  "Check backup",
                                  "Compare",
                                  "Activity",
                                ][n.priority]
                              }
                            </b>
                            <span className="notice-text">{n.label}</span>
                            <small
                              title={
                                groups.has(n.key)
                                  ? n.items[0].candidate.path
                                  : undefined
                              }
                            >
                              {groups.has(n.key)
                                ? name(n.items[0].candidate.path)
                                : ""}
                            </small>
                            <strong>›</strong>
                          </button>
                        ))}
                      </div>
                    )}
                  </section>
                  {p ? (
                    <article data-folder-id={id} ref={inspectorRef}>
                      <div className="bar">
                        <b>{kind(p)}</b>
                        <button
                          disabled={p.stale}
                          onClick={() =>
                            invoke("open_folder", { id }).catch(fail)
                          }
                        >
                          <FolderOpen />
                          Open folder
                        </button>
                        <button
                          data-testid="reindex-project"
                          disabled={p.stale}
                          title="Measure this project's size and hints again"
                          onClick={() => void reindexProject(id)}
                        >
                          <RefreshCw />
                          Reindex
                        </button>
                      </div>
                      {/* The folder name, as on the cards and in Clean. A
                          README title can repeat across copies, so it is
                          shown beside the name, never instead of it. */}
                      <h1>{name(p.candidate.path) || p.title}</h1>
                      {p.title && p.title !== name(p.candidate.path) && (
                        <p className="readme-title" data-testid="readme-title">
                          {p.title}
                        </p>
                      )}
                      <code>{p.candidate.path}</code>
                      {canDesignate(p) && (
                        <div className="keeper-action">
                          <KeeperButton
                            row={p}
                            active={keeperIds.has(id)}
                            onChoose={chooseKeeper}
                            disabled={locked || !saved}
                          />
                          {keeperIds.has(id)
                            ? "Protected from checkout removal"
                            : preferred
                              ? "A keeper is already designated"
                              : "Choose a keeper for this origin"}
                        </div>
                      )}
                      <div className="review-actions">
                        {!individual(p) && (
                          <button
                            disabled={
                              !!job || p.stale || !!observed[id]?.protected
                            }
                            data-testid="review-cleanup"
                            onClick={() => inspect("artifacts", [id])}
                          >
                            Clean…
                          </button>
                        )}
                        <button
                          className="archive-start"
                          data-testid="archive-start"
                          disabled={busy || !!job || p.stale}
                          onClick={() => setArchive({ id: p.candidate.id })}
                        >
                          <Archive />
                          Archive…
                        </button>
                      </div>
                      {canCompare && !keeperIds.has(id) && !!saved && (
                        <button
                          className="review-removal"
                          data-testid="removal-start"
                          disabled={
                            busy || !!job || p.stale || observed[id]?.protected
                          }
                          onClick={startRemoval}
                        >
                          Review checkout removal…
                        </button>
                      )}
                      {!p.stale && fresh[id] && (
                        <GitEvidence item={fresh[id]} />
                      )}
                      <div className="activity">
                        <b>Activity</b>
                        <span>
                          {validWindow
                            ? months + " months"
                            : "Choose 1–120 months"}
                        </span>
                      </div>
                      {!p.stale && fresh[id] && (
                        <Evidence
                          report={fresh[id].activity}
                          folder={p.candidate.kind === "folder"}
                        />
                      )}
                      <dl>
                        <dt>License</dt>
                        <dd>
                          {p.license} · {p.license_evidence}
                        </dd>
                        <dt>HEAD commit</dt>
                        <dd>
                          {p.candidate.kind === "folder"
                            ? "Not applicable"
                            : date(p.candidate.commit)}
                        </dd>
                        <dt>First seen</dt>
                        <dd>{date(p.first_seen)}</dd>
                        <dt>Last checked</dt>
                        <dd>
                          {new Date(p.checked * 1000).toLocaleString()}{" "}
                          {p.stale && <em>Stale</em>}
                        </dd>
                        <dt>Locations</dt>
                        <dd>
                          {roots
                            .filter((s) => p.roots.includes(s.root.id))
                            .map((s) => s.root.path)
                            .join(" · ")}
                        </dd>
                        {p.candidate.group && (
                          <>
                            <dt>Git group</dt>
                            <dd>{p.candidate.group}</dd>
                          </>
                        )}
                        {p.candidate.parent && (
                          <>
                            <dt>Parent</dt>
                            <dd>{p.candidate.parent}</dd>
                          </>
                        )}
                      </dl>
                      <div className="read">
                        <BookOpen />
                        README {p.truncated && <em>Truncated</em>}
                      </div>
                      {detail ? (
                        <Preview text={detail.readme} />
                      ) : (
                        <div
                          className="pending-readme"
                          aria-label="Loading README"
                        />
                      )}
                    </article>
                  ) : (
                    <div className="empty">
                      <FileText size={38} />
                      <h2>No selection</h2>
                      {!rows.length && (
                        <button onClick={reset}>
                          Clear search and filters
                        </button>
                      )}
                    </div>
                  )}
                </div>
              )}
            </div>
          )}
        </main>
      </div>
      {choice && (
        <KeeperDialog
          choice={choice}
          close={() => setChoice(undefined)}
          changed={() => {
            if (!choice.clear && batch[choice.id]) {
              const next = { ...batch };
              delete next[choice.id];
              updateBatch(next);
              setDropped((n) => n + 1);
            }
            setChoice(undefined);
            setSaved(undefined);
            reloadKeepers((n) => n + 1);
          }}
        />
      )}
      {removal && (
        <Removal
          {...removal}
          close={() => setRemoval(undefined)}
          refresh={() => void scan(null)}
        />
      )}
      {settings && (
        <SettingsDialog
          value={preferences}
          close={() => setSettings(false)}
          save={(next) => {
            if (next.months !== months) {
              invalidate();
              setChecks({ fresh: {}, previous: {} });
              setBatch({});
            }
            setPreferences(next);
            setSettings(false);
          }}
        />
      )}
      <footer>
        <span>
          <button
            className="settings-trigger"
            title="Project settings"
            aria-label="Project settings"
            data-testid="settings"
            onClick={() => setSettings(true)}
          >
            <Settings />
            Settings
          </button>
          {rows.length} {rows.length === 1 ? "project" : "projects"} ·{" "}
          {roots.length} {roots.length === 1 ? "location" : "locations"}
        </span>
        <span>
          <ShieldCheck /> Local catalog
        </span>
        <div className="tools">
          {roots.length > 0 && (
            <>
              {" "}
              {busy ? (
                <>
                  <span role="status" data-testid="indexing-status">
                    Indexing · {progress?.counters.projects ?? 0} projects found
                    · {progress?.counters.dirs ?? 0} folders
                  </span>
                  <button onClick={() => invoke("cancel").catch(fail)}>
                    <X />
                    Cancel
                  </button>
                </>
              ) : (
                <>
                  <button disabled={!roots.length} onClick={() => scan(root)}>
                    <RefreshCw />
                    Refresh
                  </button>
                  <button
                    data-testid="reindex"
                    disabled={!roots.length}
                    title="Find projects again and measure every size and hint again"
                    onClick={() => void reindex(root)}
                  >
                    Reindex
                  </button>
                </>
              )}
            </>
          )}
        </div>
      </footer>
      {cleanupHistory && (
        <CleanupHistory close={() => setCleanupHistory(false)} />
      )}
      {queue && (
        <ArchiveBatch
          items={queue}
          close={() => {
            setQueue(undefined);
            setBatch({});
            refresh();
          }}
        />
      )}
      {archive && (
        <ArchiveDialog
          id={archive.id}
          close={() => {
            setArchive(undefined);
            // The folder may be gone after archiving (PA-I72).
            if (archive.id) refresh();
          }}
        />
      )}
      <dialog ref={optionsDialog}>
        <h2>Root settings</h2>
        <code>{active?.root.path}</code>
        <label>
          <input
            type="checkbox"
            checked={folders}
            onChange={(e) => setFolders(e.target.checked)}
          />
          Include standalone folder projects (README, manifests, Eclipse or
          Python markers)
        </label>
        <label>
          <input
            type="checkbox"
            checked={nested}
            onChange={(e) => setNested(e.target.checked)}
          />
          Include nested repositories
        </label>
        <div className="bar">
          <button onClick={() => optionsDialog.current?.close()}>Cancel</button>
          <button
            className="primary"
            data-testid="root-save"
            disabled={!active || busy}
            onClick={saveOptions}
          >
            Save and refresh
          </button>
        </div>
      </dialog>
      <dialog ref={forgetDialog}>
        <h2>
          {active?.root.single ? "Forget this project?" : "Forget this root?"}
        </h2>
        <code>{active?.root.path}</code>
        <p>
          {active?.root.single
            ? "The project stays in the catalog if another root includes it."
            : "Projects exclusive to this root will disappear from the catalog."}{" "}
          All files remain in place.
        </p>
        <div className="bar">
          <button onClick={() => forgetDialog.current?.close()}>Cancel</button>
          <button className="primary" onClick={forget}>
            {active?.root.single ? "Forget project" : "Forget root"}
          </button>
        </div>
      </dialog>
    </>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
