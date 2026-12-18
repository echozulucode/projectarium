import { useOutputSizes } from "./OutputSizes";
import {
  completedProjects,
  reconcile,
  remainingQueue,
  type Batch,
} from "./continuity";
import { useReadingPosition } from "./useReadingPosition";
import { FolderMenu } from "./FolderMenu";
import { Removal } from "./Removal";
import { SettingsDialog, loadPreferences } from "./SettingsDialog";
import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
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
} from "lucide-react";
import "./style.css";
import { KeeperDialog, KeeperButton, type KeeperChoice } from "./Keeper";
import { SpaceReceipt, size, type SpaceSample } from "./SpaceReceipt";
import { ageSignal, duplicateGroups, isOlder, lastSignal } from "./triage";
import { DuplicateList } from "./DuplicateList";
import "./library.css";
import {
  CleanupHistory,
  OpenLocation,
  HistorySearch,
  matchesPath,
} from "./RecoveryHistory";
import { ArchiveQueue, type QueueReview } from "./ArchiveQueue";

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
  counters: { dirs: number; readmes: number };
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
// All user content remains text. Only block formatting is supported, with a
// node budget so a README full of line breaks cannot flood the webview.
function Preview({ text }: { text: string }) {
  if (!text.trim()) return <p>No readable README indexed.</p>;
  if (
    text.split("\n", 1501).length > 1500 ||
    text.split("`", 1501).length > 1500
  )
    return <pre>{text}</pre>;
  return (
    <div className="preview">
      {text.split("```").map((block, i) => {
        if (i % 2) return <pre key={i}>{block}</pre>;
        return (
          <div key={i}>
            {block.split(/\r?\n/).map((line, j) => {
              const h = line.match(/^(#{1,6})\s+(.+)/);
              if (h)
                return h[1].length === 1 ? (
                  <h2 key={j}>{h[2]}</h2>
                ) : (
                  <h3 key={j}>{h[2]}</h3>
                );
              return <div key={j}>{line.replace(/^[-*] /, "• ") || " "}</div>;
            })}
          </div>
        );
      })}
    </div>
  );
}

const when = (s: number) => new Date(s * 1000).toLocaleString();
const activityFilters = {
  older: "Older projects",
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
  if (filter === "older") return isOlder(a);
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
  direct_confirmation: boolean;
  warnings: string[];
  version: number;
  operation_id: string;
  expires: number;
  mode: Mode;
  entries: CleanupEntry[];
  exclusions: string[];
};
type CleanupReview = { plan: CleanupOptions; phrase: string };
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
}: {
  receipt: ActionReceipt;
  space?: Readings;
}) {
  const deleting = receipt.permanent;
  const reclaimed = receipt.items.reduce(
    (sum, item) => sum + item.reclaimed_bytes,
    0,
  );
  const success = deleting ? "deleted" : "quarantined";
  const moved = receipt.items.filter((item) => item.status === success);
  const failed = receipt.items.filter((item) => item.status !== success);
  const total = deleting
    ? receipt.items.reduce((n, i) => n + i.deleted_bytes, 0)
    : moved.reduce((n, i) => n + i.entry.bytes, 0);
  const change =
    space?.before && space.after && space.before.drive === space.after.drive
      ? space.after.free - space.before.free
      : null;
  return (
    <section data-testid="cleanup-receipt">
      <p className="cleanup-count">
        <strong>
          {moved.length} {success}
        </strong>{" "}
        · {size(total)} {deleting ? "removed" : "moved"}
        {failed.length > 0 && " · " + failed.length + " incomplete"}
      </p>
      {deleting && (
        <p data-testid="reclaimed">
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
        {space && (
          <SpaceReceipt
            kind={deleting ? "delete" : "cleanup"}
            bytes={total}
            {...space}
          />
        )}

        {moved.map(({ entry }) => (
          <FileMove key={entry.id} entry={entry} deleting={deleting} />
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

// Keep confirmation and receipt independent of watcher refreshes.
function Cleanup({
  result: { options, snapshot, failure, prior },
  completed,
  continuation,
  scopeChanged,
  retry,
  checking,
  stale,
  close,
  refresh,
  switchMode,
}: {
  result: InspectionResult;
  completed: (ids: Set<string>) => void;
  continuation?: { count: number; disabled: boolean; review: () => void };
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
  const [recoverable, setRecoverable] = useState(
    () => !!prior && [...prior.values()].some((v) => v.recoverable),
  );
  const deleting = mode === "artifacts" && !recoverable;
  const [selected, setSelected] = useState<string[]>(
    () =>
      options?.entries
        .filter(
          (e) => e.recommended && (!prior || prior.get(outputKey(e))?.checked),
        )
        .map((e) => e.id) ?? [],
  );
  const [review, setReview] = useState<CleanupReview>();
  const [confirmation, setConfirmation] = useState("");
  const [receipt, setReceipt] = useState<ActionReceipt>();
  const [space, setSpace] = useState<Readings>();
  const [error, setError] = useState("");
  const [stage, setStage] = useState("");
  const [expired, setExpired] = useState(false);
  const plan = review?.plan ?? options;
  const direct = !!options?.direct_confirmation && !review;
  const applying = !!stage && (!!review || direct);
  const invalid = expired || stale || scopeChanged || !!error || checking;
  const [openError, setOpenError] = useState("");
  const currentKeys = new Set(options?.entries.map(outputKey));
  const missing =
    prior && options ? [...prior].filter(([key]) => !currentKeys.has(key)) : [];
  function recheck() {
    const previous: PriorOutput = new Map(prior);
    for (const entry of options?.entries ?? []) {
      previous.set(outputKey(entry), {
        hint: entry.revision_hint,
        recoverable,
        checked: selected.includes(entry.id),
        source: entry.source,
      });
    }
    retry(previous);
  }
  const bytes = plan?.entries.reduce(
    (sum, e) => sum + (review || selected.includes(e.id) ? e.bytes : 0),
    0,
  );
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
            ? "Processing " +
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
    if (receipt) return;
    const timer = setTimeout(
      () => setExpired(true),
      Math.max(0, (plan ?? snapshot).expires * 1000 - Date.now()),
    );
    return () => clearTimeout(timer);
  }, [plan, snapshot, receipt, error]);
  async function prepare() {
    if (!options || !selected.length || stage || invalid || review) return;
    setStage("Preparing the selected items…");
    try {
      const result = await invoke<CleanupReview>(
        deleting ? "review_deletion" : "review_cleanup",
        {
          operationId: options.operation_id,
          selected,
        },
      );
      setReview(result);
      setStage("");
    } catch (e) {
      reject(e);
    }
  }
  const canSelect =
    selected.length > 0 && selected.length <= 128 && !stage && !invalid;
  const canApply =
    (direct
      ? canSelect
      : !!review && !!review.phrase && confirmation === review.phrase) &&
    !stage &&
    !invalid &&
    !receipt;
  async function apply() {
    if (!canApply || !plan) return;
    setStage("Revalidating selected items…");
    dialog.current?.scrollTo(0, 0);
    try {
      const before = await sampleSpace();
      const result = deleting
        ? await invoke<ActionReceipt>("delete_artifacts", {
            operationId: plan.operation_id,
            selected: direct ? selected : [],
            confirmed: true,
            confirmation: direct ? null : confirmation,
          })
        : direct
          ? await invoke<ActionReceipt>("confirm_artifacts", {
              operationId: plan.operation_id,
              selected,
              confirmed: true,
            })
          : await invoke<ActionReceipt>("apply_cleanup", {
              operationId: plan.operation_id,
              confirmation,
            });
      setSpace({ before, after: await sampleSpace() });
      setReceipt(result);
      if (options && mode === "artifacts")
        completed(completedProjects(options.entries, result.items));
      setStage("");
    } catch (e) {
      reject(e);
    } finally {
      refresh();
    }
  }
  return (
    <dialog
      className="report cleanup"
      data-testid="preview-report"
      ref={dialog}
      onClose={close}
      onCancel={(e) => {
        if (applying || checking) e.preventDefault();
      }}
    >
      <div className="bar">
        <h2>
          {receipt
            ? receipt.items.some(
                (i) => !["deleted", "quarantined"].includes(i.status),
              )
              ? "Cleanup incomplete"
              : "Cleanup complete"
            : review
              ? deleting
                ? "Confirm permanent deletion"
                : "Confirm quarantine"
              : mode === "artifacts"
                ? "Clean build output"
                : "Squeaky Clean"}
        </h2>
        <button
          data-testid={review || receipt ? "cleanup-close" : "close-report"}
          disabled={applying || checking}
          onClick={close}
        >
          <X />
          Close
        </button>
      </div>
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
        <>
          <CleanupResult receipt={receipt} space={space} />
          {continuation && receipt.mode === "artifacts" && (
            <button
              className="primary"
              data-testid="continue-cleanup"
              disabled={continuation.disabled}
              onClick={continuation.review}
            >
              {continuation.disabled
                ? "Checking remaining projects…"
                : "Review next " +
                  continuation.count +
                  (continuation.count === 1 ? " project…" : " projects…")}
            </button>
          )}
        </>
      ) : (
        <>
          {failure && (
            <p className="blocked" role="alert">
              Read-only review · {failure}
            </p>
          )}
          {scopeChanged && !applying && (
            <p role="alert">
              The selection changed. Close this review and check the remaining
              projects.
            </p>
          )}
          {(expired || stale) && !scopeChanged && !applying && (
            <p role="alert">
              {stale ? "Catalog refreshed." : "Plan expired."} Recheck before
              continuing.
            </p>
          )}
          {(invalid || failure || !plan?.entries.length) &&
            !scopeChanged &&
            !stage && (
              <button
                data-testid="recheck-output"
                disabled={checking}
                onClick={recheck}
              >
                <RefreshCw /> {checking ? "Rechecking…" : "Recheck output"}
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
          <Warnings snapshot={snapshot} extra={plan?.warnings ?? []} />
          {mode === "artifacts" &&
            options &&
            !review &&
            snapshot.projects.map((project) => {
              const file = project.inspection.items.find(
                (i) => i.group === "protected" && i.reason === "Tracked by Git",
              );
              return (
                file && (
                  <p key={project.id}>
                    <bdi>
                      {name(project.path)} / {file.path}
                    </bdi>{" "}
                    is tracked by Git. Keep it in place.{" "}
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
            })}
          {openError && <p role="alert">{openError}</p>}
          {mode === "squeaky" && (
            <p className="blocked">
              Ignored files can include personal work. Leave anything you need
              unchecked.
            </p>
          )}
          {plan && (
            <>
              {plan.entries.length ? (
                <>
                  <div className="cleanup-note" data-testid="move-impact">
                    {deleting ? (
                      <>
                        <strong>{size(bytes ?? 0)} selected</strong> · Permanent
                        deletion includes local edits. Cannot be undone.
                      </>
                    ) : (
                      <>
                        <strong>{size(bytes ?? 0)} to quarantine</strong> · No
                        disk space is freed.
                        <code dir="ltr">
                          {plan.entries[0].destination.replace(
                            /[\\/][^\\/]+$/,
                            "",
                          )}
                        </code>
                      </>
                    )}
                  </div>
                  <div
                    className="move-list"
                    key={review ? "confirm" : "choose"}
                  >
                    {plan.entries.map((entry) => (
                      <section key={entry.id}>
                        <label className="output-row">
                          {!review && (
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
                          )}
                          {entry.directory ? (
                            <Folder size={17} />
                          ) : (
                            <FileText size={17} />
                          )}
                          <strong>
                            <bdi>{name(entry.source)}</bdi>
                            {prior &&
                              prior.get(outputKey(entry))?.hint !==
                                entry.revision_hint && (
                                <small className="changed-output">
                                  {" "}
                                  {prior.has(outputKey(entry))
                                    ? "Changed"
                                    : "New"}{" "}
                                  · Eligible
                                </small>
                              )}
                          </strong>
                          <span>
                            {entry.directory ? "Entire folder" : "File"} ·{" "}
                            {size(entry.bytes)}
                          </span>
                        </label>
                        <small className="output-path">
                          <bdi>{entry.source}</bdi>
                        </small>
                      </section>
                    ))}
                  </div>
                  {!review && selected.length > 128 && (
                    <p role="alert">Select up to 128 items at a time.</p>
                  )}
                  <div className="cleanup-controls">
                    {plan.entries.length > 1 && (
                      <strong>
                        {review ? plan.entries.length : selected.length}{" "}
                        selected
                      </strong>
                    )}
                    {direct ? (
                      <button
                        data-testid="cleanup-apply"
                        className="primary"
                        disabled={!canApply}
                        onClick={apply}
                      >
                        {deleting ? "Delete permanently" : "Move to quarantine"}
                      </button>
                    ) : !review ? (
                      <button
                        data-testid="cleanup-review"
                        className="primary"
                        disabled={!canSelect}
                        onClick={prepare}
                      >
                        Review selection
                      </button>
                    ) : (
                      <>
                        {plan.entries.length > 1 && (
                          <small>
                            An interruption can leave cleanup incomplete.
                          </small>
                        )}
                        <label>
                          Type{" "}
                          <strong data-testid="cleanup-phrase">
                            {review.phrase}
                          </strong>{" "}
                          to confirm.
                          <input
                            data-testid="cleanup-confirm"
                            autoComplete="off"
                            spellCheck={false}
                            value={confirmation}
                            disabled={invalid || !!stage}
                            onChange={(e) => setConfirmation(e.target.value)}
                          />
                        </label>
                        <button
                          className="quarantine"
                          data-testid="cleanup-apply"
                          disabled={!canApply}
                          onClick={apply}
                        >
                          {deleting
                            ? "Delete permanently"
                            : "Move to quarantine"}
                        </button>
                      </>
                    )}
                  </div>
                </>
              ) : (
                <p>No items qualify for cleanup.</p>
              )}
            </>
          )}
          {!review && (
            <button
              type="button"
              className="switch-cleanup"
              data-testid={
                mode === "artifacts" ? "preview-squeaky" : "preview-artifacts"
              }
              disabled={!!stage || stale || scopeChanged}
              onClick={() =>
                switchMode(mode === "artifacts" ? "squeaky" : "artifacts")
              }
            >
              {mode === "artifacts" ? "Squeaky Clean…" : "Build output only…"}
            </button>
          )}
          <details
            key={review ? "approved" : "draft"}
            className="cleanup-evidence"
            data-testid="cleanup-evidence"
          >
            <summary>
              Details
              {plan?.exclusions.length
                ? " · " + plan.exclusions.length + " excluded"
                : ""}
            </summary>
            <p>
              Checked {when(snapshot.checked)} · Expires{" "}
              {when((plan ?? snapshot).expires)}
            </p>
            {mode === "artifacts" && !review && !!plan?.entries.length && (
              <label>
                <input
                  type="checkbox"
                  data-testid="keep-output-copy"
                  checked={recoverable}
                  disabled={invalid || !!stage}
                  onChange={(e) => setRecoverable(e.target.checked)}
                />
                Move to quarantine instead (frees no space)
              </label>
            )}
            <p>
              Sizes are logical file sizes. Whole folders include local edits.
              Items are checked again before cleanup.
            </p>
            {plan?.entries.map((entry) => (
              <FileMove key={entry.id} entry={entry} deleting={deleting} />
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
function ArchiveReview({
  plan,
  apply,
}: {
  plan: ArchivePlan;
  apply: (excluded: string[]) => void;
}) {
  const [excluded, setExcluded] = useState(new Set<string>());
  const [filter, setFilter] = useState("");
  const [limit, setLimit] = useState(100);
  const retained = plan.files.filter((file) => !excluded.has(file.path));
  const visible = retained.filter((file) =>
    file.path.toLowerCase().includes(filter.toLowerCase()),
  );
  const count = retained.filter((file) => !file.directory).length;
  return (
    <>
      <p className="blocked">
        <strong>Unencrypted ZIP.</strong> The archive may contain credentials,
        private files and Git history. Keep it in a trusted location. The
        original project stays in place. The ZIP needs extra space, plus a
        temporary copy for verification.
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
      {plan.optional.length > 0 && (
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
        onClick={() => apply([...excluded])}
      >
        Create and verify ZIP
      </button>
    </>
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
  const [query, setQuery] = useState("");
  const [incomplete, setIncomplete] = useState<string[]>([]);
  const [receipts, setReceipts] = useState<ArchiveReceipt[]>([]);
  const [space, setSpace] = useState<Readings>();
  const [confirm, setConfirm] = useState<ArchiveReceipt>();
  const [restored, setRestored] = useState<string>();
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
        if (id) {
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
    setStage("Creating and verifying ZIP…");
    try {
      const before = await sampleSpace();
      const receipt = await invoke<ArchiveReceipt>("archive_apply", {
        id: plan.id,
        excluded,
      });
      setPlan(undefined);
      setSpace({ before, after: await sampleSpace() });
      setReceipts([receipt]);
      onCreated?.(receipt.id);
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
      ) : error ? null : plan ? (
        <ArchiveReview plan={plan} apply={apply} />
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

function App() {
  const [facets, setFacets] = useState(true);
  const [inspector, setInspector] = useState(true);
  const [size, setSize] = useState("M");
  const [roots, setRoots] = useState<State[]>([]);
  const [relink, setRelink] = useState<Relink>();
  const [root, setRoot] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [license, setLicense] = useState("");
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
  const [cleanup, setCleanup] = useState<{
    result: InspectionResult;
    queue?: string[];
    token: number;
  }>();

  const [job, setJob] = useState("");
  const epoch = useRef(0);
  const [queue, setQueue] = useState<{ id: string; path: string }[]>();
  const [sort, setSort] = useState("priority");
  const [expanded, setExpanded] = useState(true);
  const [part, setPart] = useState(0);
  const [loadedQuery, setLoadedQuery] = useState("");
  const [version, bump] = useState(0);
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
  const browsingOlder = !finding && rating === "older";
  const olderOnly = comparing && rating === "older";
  const olderCount = results.filter(
    (row) => !row.stale && matches(row, "older"),
  ).length;
  const duplicates = React.useMemo(
    () => duplicateGroups(results, observed, false),
    [results, observed],
  );
  const output = useOutputSizes(
    JSON.stringify([queryKey, rating, finding, months]),
  );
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
    setPart(0);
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
        (row) => matches(row, rating) && !(rating === "older" && row.stale),
      );
  if (notice && notice.key !== "quiet")
    rows.sort(
      (a, b) => Number(matches(b, "changes")) - Number(matches(a, "changes")),
    );
  if (
    notice?.key === "quiet" ||
    (!comparing && ["older", "quiet", "low", "dormant"].includes(rating))
  ) {
    const age = (row: Project) =>
      ageSignal(reports[row.candidate.id]) ?? Infinity;
    rows.sort(
      (a, b) =>
        age(a) - age(b) || a.candidate.path.localeCompare(b.candidate.path),
    );
  }
  if (output.ranked && !comparing) rows.sort(output.compare);
  const checkedCount = results.filter(
    (row) => !row.stale && fresh[row.candidate.id],
  ).length;
  const [selected, select] = useState("");
  const inspectorRef = useRef<HTMLElement>(null);
  const [details, setDetails] = useState<Map<string, Detail>>(new Map());
  const [progress, setProgress] = useState<Scan>();
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState("");
  const [folders, setFolders] = useState(false);
  const [nested, setNested] = useState(false);
  const [ready, setReady] = useState(false);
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
  const current = rows.find((p) => p.candidate.id === selected) ?? rows[0];
  const id = current?.candidate.id;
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
  };
  const fail = (e: unknown) => setError(String(e));
  const reset = () => {
    setFinding("");
    setBatch({});
    setRating("");
    setText("");

    setLicense("");
  };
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
    setPart(0);
  }, [batch, rows, busy, loadedQuery, queryKey]);
  const includesSingle = selectable.some(
    (row) => batch[row.candidate.id] && individual(row),
  );
  const locked = busy || !!job || loadedQuery !== queryKey;
  const refreshingScope = finding
    ? rechecking
    : !!rating && ids.some((key) => previous[key] && !fresh[key]);
  const batchLocked = locked || refreshingScope || !saved;
  const group = Math.min(part, Math.max(0, Math.ceil(ids.length / 32) - 1));
  const start = group * 32;
  const subset = ids.slice(start, start + 32);
  const remaining = cleanup?.queue
    ? remainingQueue(
        cleanup.queue,
        ids,
        cleanup.result.snapshot.projects.map((p) => p.id),
      )
    : [];
  const following = remaining.slice(0, 32);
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
        setPart(0);
        setBatch(next);
      }}
    />
  );

  useEffect(() => {
    if (!ready || busy || !validWindow || paused) return;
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
      const flush = () => {
        if (!active()) return;
        const updates = pending;
        pending = {};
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
          } catch {
            // Leave unavailable projects unchecked.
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
  }, [ready, busy, version, months, paused, workers]);
  useEffect(() => {
    setFinding((prev) => (prev === "duplicates" ? prev : ""));
    setBatch({});
    setPart(0);
  }, [text, license, root]);
  async function inspect(
    mode: Mode,
    targets: string[],
    prior?: PriorOutput,
    queue?: string[],
  ) {
    const token = epoch.current;
    setError("");
    setJob("Inspecting " + targets.length + " projects");
    try {
      let result: InspectionResult;
      try {
        const { snapshot, ...options } = await invoke<CleanupDraft>(
          "cleanup_options",
          { ids: targets, mode },
        );
        result = { snapshot, options };
      } catch (e) {
        if (token !== epoch.current) return;
        const snapshot = await invoke<Plan>("preview", { ids: targets, mode });
        result = { snapshot, failure: String(e) };
      }
      if (token === epoch.current)
        setCleanup({ result: { ...result, prior }, token, queue });
    } catch (e) {
      fail(e);
    } finally {
      setJob("");
    }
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
    const listening = listen<Scan>("progress", ({ payload }) => {
      if (payload.outcome === "scanning") setProgress(payload);
      else {
        setProgress(undefined);
        if (!payload.root && payload.message) fail(payload.message);
        refresh();
      }
    });
    listening.then(() => invoke("watch")).catch(fail);
    invoke<State[]>("roots")
      .then((list) => {
        if (list.length) void scan(null);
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
    };
  }, []);
  useEffect(() => {
    if (busy) invalidate();
  }, [busy]);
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
        if (live) fail(e);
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
        <FolderMenu rows={rows} roots={roots} />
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
                aria-pressed={browsingOlder}
                onClick={() => showView("", browsingOlder ? "" : "older")}
              >
                <Clock3 /> Older projects <span>{olderCount}</span>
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
            </div>
            <small className="library-progress" data-testid="coverage">
              {checkedCount} of {results.length} checked
              {paused ? " · Paused" : ""}
            </small>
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
          {job && (
            <div className="job" role="status">
              <progress />
              {job}
            </div>
          )}
          {cleanup && (
            <Cleanup
              key={
                cleanup.result.options?.operation_id ??
                cleanup.result.snapshot.operation_id
              }
              result={cleanup.result}
              checking={!!job || busy}
              scopeChanged={
                !!cleanup.queue &&
                cleanup.result.snapshot.projects.some(
                  (p) => batch[p.id] !== p.path || visible.get(p.id) !== p.path,
                )
              }
              completed={(done) => {
                if (!cleanup.queue || !done.size) return;
                updateBatch((current) =>
                  Object.fromEntries(
                    Object.entries(current).filter(([key]) => !done.has(key)),
                  ),
                );
                setPart(0);
              }}
              continuation={
                following.length
                  ? {
                      count: following.length,
                      disabled: batchLocked || includesSingle,
                      review: () =>
                        void inspect(
                          "artifacts",
                          following,
                          undefined,
                          remaining,
                        ),
                    }
                  : undefined
              }
              retry={(prior) =>
                void inspect(
                  cleanup.result.snapshot.mode,
                  cleanup.result.snapshot.projects.map((p) => p.id),
                  prior,
                  cleanup.queue,
                )
              }
              switchMode={(mode) => {
                setCleanup(undefined);
                void inspect(
                  mode,
                  cleanup.result.snapshot.projects.map((p) => p.id),
                  undefined,
                  cleanup.queue,
                );
              }}
              stale={cleanup.token !== epoch.current}
              close={() => setCleanup(undefined)}
              refresh={refresh}
            />
          )}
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
          ) : (
            <div className="columns">
              <section className="results" ref={resultsRef}>
                {" "}
                {(comparing || browsingOlder) && (
                  <div className="library-title">
                    <div>
                      <h2>{comparing ? "Duplicates" : "Older projects"}</h2>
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
                            (output.ranked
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
                      {output.ranked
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
                      setPart(0);
                      setBatch(
                        Object.fromEntries(
                          bulk.map((r) => [r.candidate.id, r.candidate.path]),
                        ),
                      );
                    }}
                  >
                    Select all ({bulk.length})
                  </button>
                  {output.controls(rows, locked)}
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
                  {rechecking &&
                    (paused ? (
                      <button onClick={() => setPaused(false)}>
                        Resume checks
                      </button>
                    ) : (
                      <small>Rechecking previous results…</small>
                    ))}
                  {ids.length > 0 ? (
                    <>
                      <span data-testid="selected-count">
                        {ids.length} selected
                      </span>
                      <button disabled={!!job} onClick={() => setBatch({})}>
                        Clear
                      </button>
                      {!includesSingle && ids.length > 32 && (
                        <select
                          aria-label="Cleanup review group"
                          value={group}
                          onChange={(e) => setPart(Number(e.target.value))}
                        >
                          {Array.from(
                            { length: Math.ceil(ids.length / 32) },
                            (_, i) => (
                              <option key={i} value={i}>
                                Cleanup {i * 32 + 1}–
                                {Math.min(ids.length, (i + 1) * 32)}
                              </option>
                            ),
                          )}
                        </select>
                      )}
                      {!includesSingle && (
                        <button
                          data-testid="batch-cleanup"
                          disabled={batchLocked || !subset.length}
                          onClick={() =>
                            inspect("artifacts", subset, undefined, ids)
                          }
                        >
                          Review cleanup…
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
                            : "Select projects to review cleanup or archives"}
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
                      setPart(0);
                    }}
                  />
                ) : browsingOlder ? (
                  <div className="age-list">
                    {rows.map((row) => {
                      const key = row.candidate.id;
                      const item = observed[key];
                      const a = item.activity;
                      const latest = ageSignal(a);
                      const copies = groups.get(item.git.origin ?? "");
                      return (
                        <div className="age-row" data-folder-id={key} key={key}>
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
                              {output.label(key) ?? activityAge(a)}
                            </span>
                            <span className="age-path">
                              {row.candidate.path}
                            </span>
                            <span className="age-source">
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
                          data-checkout={row.candidate.id}
                          aria-pressed={row.candidate.id === id}
                          key={row.candidate.id}
                          title={row.candidate.path}
                          onClick={() => select(row.candidate.id)}
                          onDoubleClick={() => setInspector(true)}
                        >
                          <ProjectTile project={row} />
                          {output.label(row.candidate.id)}
                          {keeperIds.has(row.candidate.id) && (
                            <span className="keeper-tag">Keeper</span>
                          )}
                          <strong>{name(row.candidate.path)}</strong>
                          <span className="meta">
                            {row.stale && <em>Stale · </em>}
                            {kind(row)} ·{" "}
                            {row.license === "absent"
                              ? "No license"
                              : row.license === "unknown"
                                ? "License unknown"
                                : row.license}
                          </span>
                          {reports[row.candidate.id] && (
                            <span
                              className="signal"
                              data-rating={reports[row.candidate.id].rating}
                            >
                              {reports[row.candidate.id].rating} ·{" "}
                              {lastSignal(reports[row.candidate.id])
                                ? date(lastSignal(reports[row.candidate.id]))
                                : ageSignal(reports[row.candidate.id])
                                  ? "Folder estimate · " +
                                    date(ageSignal(reports[row.candidate.id]))
                                  : "No dated signal"}
                              {matches(row, "changes") && " · Local changes?"}
                            </span>
                          )}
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
                      {background ? (
                        <button
                          onClick={() => {
                            setPaused(true);
                            setBackground("");
                          }}
                        >
                          Pause
                        </button>
                      ) : paused ? (
                        <button onClick={() => setPaused(false)}>
                          Resume checks
                        </button>
                      ) : null}
                    </div>
                    {expanded && notices.length > 0 && (
                      <div className="ranked">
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
                      </div>
                      <h1>{p.title || name(p.candidate.path)}</h1>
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
                              busy ||
                              !!job ||
                              p.stale ||
                              !!observed[id]?.protected
                            }
                            data-testid="review-cleanup"
                            onClick={() => inspect("artifacts", [id])}
                          >
                            Review cleanup…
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
                      {!p.stale && fresh[id] && !busy && (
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
                  <span role="status">
                    Scanning {progress?.counters.dirs ?? 0} folders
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
                    disabled={!roots.length}
                    title="Reread all indexed documents"
                    onClick={() => scan(root, true)}
                  >
                    Force refresh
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
        <ArchiveQueue
          items={queue}
          Dialog={ArchiveDialog}
          close={() => {
            setQueue(undefined);
            setBatch({});
          }}
        />
      )}
      {archive && (
        <ArchiveDialog id={archive.id} close={() => setArchive(undefined)} />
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
