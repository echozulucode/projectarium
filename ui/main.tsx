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
import { duplicateGroups, isOlder, lastSignal } from "./triage";
import { DuplicateList } from "./DuplicateList";
import "./library.css";
import { ArchiveQueue } from "./ArchiveQueue";

type Root = { id: string; path: string; nested: boolean; folders: boolean };
type Scan = {
  root: string;
  outcome: string;
  counters: { dirs: number; readmes: number };
  message: string;
};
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
function CleanupChoice({
  paths,
  choose,
  close,
}: {
  paths: string[];
  choose: (m: Mode) => void;
  close: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    ref.current?.showModal();
  }, []);
  return (
    <dialog ref={ref} className="cleanup-choice" onClose={close}>
      <div className="bar">
        <h2>Review cleanup</h2>
        <button onClick={close}>
          <X />
          Close
        </button>
      </div>
      <p>
        Choose what to inspect. Nothing moves until you select files and type a
        confirmation.
      </p>
      <div className="scope">
        {paths.map((path) => (
          <code key={path}>{path}</code>
        ))}
      </div>
      <button
        data-testid="preview-artifacts"
        onClick={() => choose("artifacts")}
      >
        <strong>Build artifacts</strong>
        <small>
          Check generated files in supported Cargo, npm and Python projects.
        </small>
      </button>
      <button data-testid="preview-squeaky" onClick={() => choose("squeaky")}>
        <strong>Squeaky Clean</strong>
        <small>
          Also review files ignored by this repository. Personal files and
          reference checkouts stay protected.
        </small>
      </button>
    </dialog>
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
  const { items, blockers } = project.inspection;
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
  version: number;
  operation_id: string;
  expires: number;
  mode: Mode;
  entries: CleanupEntry[];
  exclusions: string[];
};
type CleanupReview = { plan: CleanupOptions; phrase: string };
type ActionReceipt = {
  version: number;
  operation_id: string;
  mode: Mode;
  finished: number;
  receipt_path: string;
  items: { entry: CleanupEntry; status: string; message: string }[];
  exclusions: string[];
};

function FileMove({ entry }: { entry: CleanupEntry }) {
  return (
    <div className="move">
      <strong>{entry.bytes.toLocaleString()} bytes</strong> · {entry.reason}
      <dl>
        <dt>Source</dt>
        <dd>
          <code>
            <bdi>{entry.source}</bdi>
          </code>
        </dd>
        <dt>Quarantine</dt>
        <dd>
          <code>
            <bdi>{entry.destination}</bdi>
          </code>
        </dd>
      </dl>
      <details>
        <summary>Git state at review</summary>
        <p>
          HEAD <code>{entry.head}</code>
        </p>
        <p>
          Index <code>{entry.index_stamp}</code>
        </p>
      </details>
    </div>
  );
}

function Exclusions({ items }: { items: string[] }) {
  if (!items.length) return null;
  return (
    <details open className="exceptions">
      <summary>Excluded from this operation ({items.length})</summary>
      <ul>
        {items.map((reason, i) => (
          <li key={i}>{reason}</li>
        ))}
      </ul>
    </details>
  );
}

// This dialog has a separate lifecycle from the read-only snapshot. A watcher
// event must never dismiss a receipt or substitute new files during review.
function Cleanup({
  ids,
  mode,
  close,
  refresh,
}: {
  ids: string[];
  mode: Mode;
  close: () => void;
  refresh: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [options, setOptions] = useState<CleanupOptions>();
  const [selected, setSelected] = useState<string[]>([]);
  const [review, setReview] = useState<CleanupReview>();
  const [confirmation, setConfirmation] = useState("");
  const [receipt, setReceipt] = useState<ActionReceipt>();
  const [error, setError] = useState("");
  const [stage, setStage] = useState(
    "Checking current files and Git evidence…",
  );
  const [expired, setExpired] = useState(false);
  const plan = review?.plan ?? options;
  const applying = !!stage && !!review;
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
    invoke<CleanupOptions>("cleanup_options", { ids, mode })
      .then((result) => {
        setOptions(result);
        setStage("");
      })
      .catch(reject);
    const progress = listen<[number, number, string]>(
      "cleanup-progress",
      ({ payload: [n, total, id] }) => {
        setStage((s) =>
          s ? "Processing " + n + " of " + total + " · " + id : "",
        );
      },
    );
    return () => {
      void progress.then((stop) => stop());
    };
  }, [ids, mode]);
  useEffect(() => {
    dialog.current?.scrollTo(0, 0);
    if (!plan || receipt) return;
    const timer = setTimeout(
      () => setExpired(true),
      Math.max(0, plan.expires * 1000 - Date.now()),
    );
    return () => clearTimeout(timer);
  }, [plan, receipt, error]);
  async function prepare() {
    if (!options || !selected.length || stage || expired || review || error)
      return;
    setStage("Preparing the selected files…");
    try {
      const result = await invoke<CleanupReview>("review_cleanup", {
        operationId: options.operation_id,
        selected,
      });
      setReview(result);
      setStage("");
    } catch (e) {
      reject(e);
    }
  }
  const canApply =
    !!review &&
    !!review.phrase &&
    confirmation === review.phrase &&
    !stage &&
    !error &&
    !expired &&
    !receipt;
  async function apply() {
    if (!canApply || !review) return;
    setStage("Revalidating selected files…");
    dialog.current?.scrollTo(0, 0);
    try {
      const result = await invoke<ActionReceipt>("apply_cleanup", {
        operationId: review.plan.operation_id,
        confirmation,
      });
      setReceipt(result);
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
      ref={dialog}
      onClose={close}
      onCancel={(e) => {
        if (applying) e.preventDefault();
      }}
    >
      <div className="bar">
        <h2>
          {receipt
            ? "Quarantine receipt"
            : review
              ? "Confirm quarantine"
              : mode === "artifacts"
                ? "Select artifact files"
                : "Squeaky Clean · Select files"}
        </h2>
        <button data-testid="cleanup-close" disabled={applying} onClick={close}>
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
          {error} Close and review the files again before retrying.
        </p>
      )}
      {receipt ? (
        <section data-testid="cleanup-receipt">
          <p>
            {when(receipt.finished)} · {receipt.mode} · {receipt.items.length}{" "}
            file results
          </p>
          <code>{receipt.operation_id}</code>
          <p>Receipt file</p>
          <code>{receipt.receipt_path}</code>
          <p>Check each result below. Quarantined files remain on disk.</p>
          {receipt.items.map(({ entry, status, message }) => (
            <section key={entry.id} className="inspection">
              <strong>{status}</strong> · {message}
              <FileMove entry={entry} />
            </section>
          ))}
          <Exclusions items={receipt.exclusions} />
        </section>
      ) : (
        plan && (
          <>
            {mode === "squeaky" && (
              <p>
                Check each file you want to move. Git may ignore personal work.
                Leave anything you need unchecked.
              </p>
            )}
            <p>
              {mode === "artifacts" ? "Artifacts" : "Squeaky Clean"} · Expires{" "}
              {when(plan.expires)}
            </p>
            <code>
              v{plan.version} · {plan.operation_id}
            </code>
            <p>
              Selected files will move out of their projects into local
              quarantine. Empty directories stay in place. This frees no disk
              space. You may need to rebuild affected projects.
            </p>
            {expired && !applying && (
              <p role="alert">Plan expired. Close and inspect again.</p>
            )}
            {!plan.entries.length && <p>No files qualify for quarantine.</p>}
            {plan.entries.map((entry) => (
              <section key={entry.id} className="inspection">
                {!review && (
                  <label>
                    <input
                      type="checkbox"
                      data-testid="cleanup-entry"
                      disabled={!!stage || expired || !!error}
                      checked={selected.includes(entry.id)}
                      onChange={(e) =>
                        setSelected(
                          e.target.checked
                            ? [...selected, entry.id]
                            : selected.filter((id) => id !== entry.id),
                        )
                      }
                    />
                    Include <bdi>{name(entry.source)}</bdi>
                  </label>
                )}
                <FileMove entry={entry} />
              </section>
            ))}
            <Exclusions items={plan.exclusions} />
            <p>
              <strong>
                {review ? plan.entries.length : selected.length} selected ·{" "}
                {bytes?.toLocaleString()} apparent bytes
              </strong>
            </p>
            {!review ? (
              <button
                data-testid="cleanup-review"
                className="primary"
                disabled={!selected.length || !!stage || expired || !!error}
                onClick={prepare}
              >
                Review selected files
              </button>
            ) : (
              <>
                <p>
                  Files will be revalidated before moving. An interruption can
                  leave some files moved. Check the receipt for individual
                  results.
                </p>
                <label>
                  Type{" "}
                  <strong data-testid="cleanup-phrase">{review.phrase}</strong>{" "}
                  to confirm this selection.
                  <input
                    data-testid="cleanup-confirm"
                    autoComplete="off"
                    spellCheck={false}
                    value={confirmation}
                    disabled={expired || !!stage || !!error}
                    onChange={(e) => setConfirmation(e.target.value)}
                  />
                </label>
                <button
                  className="quarantine"
                  data-testid="cleanup-apply"
                  disabled={!canApply}
                  onClick={apply}
                >
                  Move selected files to quarantine
                </button>
              </>
            )}
          </>
        )
      )}
    </dialog>
  );
}

function Report({
  plan,
  close,
  begin,
}: {
  plan: Plan;
  close: () => void;
  begin: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [expired, setExpired] = useState(Date.now() >= plan.expires * 1000);
  useEffect(() => {
    dialog.current?.showModal();
    const timer = setTimeout(
      () => setExpired(true),
      Math.max(0, plan.expires * 1000 - Date.now()),
    );
    return () => clearTimeout(timer);
  }, [plan]);
  return (
    <dialog
      className="report"
      data-testid="preview-report"
      ref={dialog}
      onClose={close}
    >
      <div className="bar">
        <h2>
          {plan.mode === "artifacts" ? "Artifacts" : "Squeaky Clean"} review
        </h2>
        <button data-testid="close-report" onClick={close}>
          <X />
          Close
        </button>
      </div>
      {expired ? (
        <p role="status">Preview expired. Close and inspect again.</p>
      ) : (
        <>
          <p>
            Read-only · {plan.projects.length} projects · Apparent file sizes
            only. Reclaimable space is unknown.
          </p>
          <p>
            Checked {when(plan.checked)} · Expires {when(plan.expires)}
          </p>
          <code>
            v{plan.version} · {plan.operation_id}
          </code>

          <button
            className="prepare"
            data-testid="cleanup-options"
            onClick={begin}
          >
            Check files for quarantine
          </button>
          {plan.projects.map((project) => (
            <CheckoutReport key={project.id} project={project} />
          ))}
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
  const [expired, setExpired] = useState(Date.now() >= plan.expires * 1000);
  useEffect(() => {
    const timer = setTimeout(
      () => setExpired(true),
      Math.max(0, plan.expires * 1000 - Date.now()),
    );
    return () => clearTimeout(timer);
  }, [plan]);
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
        original project stays in place.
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
                  disabled={expired}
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
      {expired ? (
        <p role="alert">Archive review expired. Close and review again.</p>
      ) : (
        <button
          data-testid="archive-apply"
          className="primary"
          onClick={() => apply([...excluded])}
        >
          Create and verify ZIP
        </button>
      )}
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
  queue?: { position: number; total: number; end: () => void };
  onCreated?: (id: string) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [plan, setPlan] = useState<ArchivePlan>();
  const [incomplete, setIncomplete] = useState<string[]>([]);
  const [receipts, setReceipts] = useState<ArchiveReceipt[]>([]);
  const [confirm, setConfirm] = useState<ArchiveReceipt>();
  const [restored, setRestored] = useState<string>();
  const [stage, setStage] = useState(
    id ? "Inspecting project…" : "Reading archive history…",
  );
  const [canceling, setCanceling] = useState(false);
  const [error, setError] = useState("");
  const failed = (e: unknown) => {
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
        if (id) setPlan(await invoke<ArchivePlan>("archive_plan", { id }));
        else {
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
  async function apply(excluded: string[]) {
    if (!plan || stage || Date.now() >= plan.expires * 1000) return;
    setStage("Creating and verifying ZIP…");
    try {
      const receipt = await invoke<ArchiveReceipt>("archive_apply", {
        id: plan.id,
        excluded,
      });
      setPlan(undefined);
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
        {queue && (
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
          {queue ? (
            receipts.length ? (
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
          {!receipts.length && <p>No verified archives available.</p>}
          {receipts.map((item) => (
            <section
              key={item.id}
              className="inspection"
              data-testid="archive-receipt"
            >
              <h3>{name(item.source)}</h3>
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
  }>();
  const [settings, setSettings] = useState(false);
  const { months, workers } = preferences;
  const catalogRows = useRef<Promise<Project[]> | null>(null);
  const [observed, setObserved] = useState<Record<string, Observation>>({});
  const [finding, setFinding] = useState("");
  const [scope, setScope] = useState<{ ids: string[]; paths: string[] }>();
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
  const [batch, setBatch] = useState<Record<string, string>>({});
  const [plan, setPlan] = useState<Plan>();
  const [cleanup, setCleanup] = useState<{ ids: string[]; mode: Mode }>();
  const [job, setJob] = useState("");
  const epoch = useRef(0);
  const [queue, setQueue] = useState<{ id: string; path: string }[]>();
  const [sort, setSort] = useState("priority");
  const [expanded, setExpanded] = useState(true);
  const [part, setPart] = useState(0);
  const [loadedQuery, setLoadedQuery] = useState("");
  const [version, bump] = useState(0);
  const queryKey = JSON.stringify([version, text, root, license]);
  const validWindow =
    Number.isInteger(+months) && +months >= 1 && +months <= 120;
  const matches = (row: Project, filter: string) =>
    matchesActivity(reports[row.candidate.id], filter);
  const comparing = finding === "duplicates";
  const browsingOlder = !finding && rating === "older";
  const olderOnly = comparing && rating === "older";
  const olderCount = results.filter(row => !row.stale && matches(row, "older")).length;
  const duplicates = React.useMemo(() => duplicateGroups(results, observed, false), [results, observed]);
  const comparisons = React.useMemo(() => olderOnly ? duplicateGroups(results, observed, true) : duplicates, [results, observed, olderOnly, duplicates]);
  const groups = React.useMemo(() => new Map(duplicates.map(g => [g.key, g.items])), [duplicates]);
  const copyCount = duplicates.reduce((n,g) => n+g.total, 0);
  const showView = (next:string, filter = "") => {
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
  const rows = comparing ? comparisons.flatMap(g => g.items) : (finding ? (notice?.items ?? []) : results).filter((row) =>
    matches(row, rating) && !(rating === "older" && row.stale),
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
      lastSignal(reports[row.candidate.id]) ?? Infinity;
    rows.sort((a, b) => age(a) - age(b) || a.candidate.path.localeCompare(b.candidate.path));
  }
  const checkedCount = results.filter(
    (row) => reports[row.candidate.id],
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
  const [archive, setArchive] = useState<{ id?: string }>();
  const forgetDialog = useRef<HTMLDialogElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const active = roots.find((s) => s.root.id === root);
  const busy = scanning || !!progress;
  const current = rows.find((p) => p.candidate.id === selected) ?? rows[0];
  const id = current?.candidate.id;
  const p = current;
  const detail = details.get(id);
  const related = (other: string) => {
    const a = observed[id]?.git,
      b = observed[other]?.git;
    return (
      id !== other &&
      !!a &&
      !!b &&
      ((!!a.origin && a.origin === b.origin) ||
        (a.remote === "local" && b.remote === "local"))
    );
  };
  const canCompare =
    p?.candidate.kind === "git" && Object.keys(observed).some(related);
  async function startRemoval() {
    const source = { id, path: p.candidate.path };
    try {
      const library = await invoke<Project[]>("search", { q: {} });
      const keepers = library
        .filter(
          (r) =>
            !r.stale && r.candidate.kind === "git" && related(r.candidate.id),
        )
        .map((r) => ({ id: r.candidate.id, path: r.candidate.path }));
      if (!keepers.length)
        throw Error("No independent survivor available. Refresh first.");
      setRemoval({ source, keepers });
    } catch (e) {
      fail(e);
    }
  }
  useLayoutEffect(() => {
    inspectorRef.current?.scrollTo(0, 0);
  }, [id]);
  const invalidate = () => {
    epoch.current++;
    setPlan(undefined);
    setObserved({});
    setBatch({});
    setFinding(prev => prev === "duplicates" ? prev : "");
    setScope(undefined);
    setBackground("");
    setRating(prev => prev === "older" ? prev : "");
  };
  const refresh = () => {
    invalidate();
    setBatch({});
    setDetails(new Map());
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
  // The unchecked filter can shrink as observations arrive.
  const visible = new Set(selectable.map((r) => r.candidate.id));
  const ids = Object.keys(batch).filter((key) => visible.has(key));
  const locked = busy || !!job || loadedQuery !== queryKey;
  const group = Math.min(part, Math.max(0, Math.ceil(ids.length / 32) - 1));
  const start = group * 32;
  const subset = ids.slice(start, start + 32);
  const checkbox = (row: Project) => (
    <input
      type="checkbox"
      data-include={row.candidate.id}
      disabled={locked || row.stale}
      checked={!!batch[row.candidate.id]}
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

  const review = (projects: string[], paths: string[]) =>
    setScope({ ids: projects, paths });
  useEffect(() => {
    if (!ready || busy || !validWindow || paused) return;
    let live = true;
    const token = epoch.current;
    const active = () => live && epoch.current === token;
    const run = async () => {
      const all = (
        await (catalogRows.current ?? invoke<Project[]>("search", { q: {} }))
      ).filter((row) => !row.stale);
      const todo = all.filter((row) => !observed[row.candidate.id]);
      let cursor = 0,
        done = all.length - todo.length;
      let pending: Record<string, Observation> = {};
      const flush = () => {
        if (!active()) return;
        const updates = pending;
        pending = {};
        if (Object.keys(updates).length)
          setObserved((prev) => ({ ...prev, ...updates }));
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
          if (active()) setBackground("");
        });
    }, 500);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [ready, busy, version, months, paused, workers]);
  useEffect(() => {
    setFinding(prev => prev === "duplicates" ? prev : "");
    setBatch({});
    setPart(0);
  }, [text, license, root]);
  async function inspect(mode: Mode, targets: string[]) {
    const token = epoch.current;
    setError("");
    setJob("Inspecting " + targets.length + " projects");
    try {
      const plan = await invoke<Plan>("preview", { ids: targets, mode });
      if (token === epoch.current) setPlan(plan);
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
          if (!list.some((s) => s.root.id === root)) setRoot(null);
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
    if (!id || details.has(id)) return;
    let live = true;
    invoke<Detail>("detail", { id })
      .then((d) => {
        if (live && d.project.candidate.id === id)
          setDetails((prev) => {
            const next = new Map(prev);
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

  async function choose() {
    try {
      const r = await invoke<Root | null>("add");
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
  async function saveOptions() {
    if (!active) return;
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
            {!finding && !browsingOlder && <div className="sizes" aria-label="Tile size">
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
            </div>}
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
        {facets && roots.length > 0 && (
          <aside>
            <div className="library-views" role="group" aria-label="Project views">
              <button data-testid="all-projects" aria-pressed={!finding && !rating && !root && !text && !license}
                onClick={() => {setRoot(null);reset();select("");}}>
                <Library /> All projects <span>{libraryCount}</span>
              </button>
              <button data-testid="older" aria-pressed={browsingOlder}
                onClick={() => showView("", browsingOlder ? "" : "older")}>
                <Clock3 /> Older projects <span>{olderCount}</span>
              </button>
              <button data-testid="duplicates" aria-pressed={comparing}
                title={copyCount+" checkouts across "+duplicates.length+" shared origins in these results"}
                onClick={() => showView(comparing ? "" : "duplicates")}>
                <Copy /> Duplicates <span>{copyCount}</span>
              </button>
            </div>
            <small className="library-progress" data-testid="coverage">
              {checkedCount} of {results.length} checked{paused ? " · Paused" : ""}
            </small>
            <div className="bar">
              <b>Roots</b>
              <button aria-label="Add root" onClick={choose} disabled={busy}>
                <Plus />
              </button>
            </div>
            <nav>
              {roots.map(({ root: r, last }) => (
                <button
                  key={r.id}
                  title={r.path}
                  className={root === r.id ? "active" : ""}
                  onClick={() => setRoot(r.id)}
                >
                  <HardDrive />
                  <span>
                    {name(r.path)}
                    <small>
                      {progress?.root === r.id ? "scanning" : last.outcome}
                    </small>
                  </span>
                  {last.outcome === "complete" ? <Check /> : <CircleAlert />}
                </button>
              ))}
            </nav>
            <button className="outline" disabled={busy} onClick={choose}>
              <FolderPlus />
              Add root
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
                <label>
                  Activity
                  <select
                    data-testid="activity-filter"
                    value={rating}
                    onChange={(e) => showView(comparing ? "duplicates" : "",e.target.value)}
                  >
                    <option value="">All activity</option>
                    {Object.entries(activityFilters).filter(([key])=> !comparing || key==="older").map(([key, label]) => (
                      <option key={key} value={key}>
                        {label} ({comparing ? duplicates.flatMap(g=>g.items).filter(r=>matches(r,key)).length : results.filter((row) => matches(row, key)).length})
                      </option>
                    ))}
                  </select>
                </label>
                <button className="age-setting" onClick={()=>setSettings(true)} title="Change the age threshold in Settings">
                  <Settings /> Older after {months} {months===1?"month":"months"}
                </button>
                {results.some((r) => r.stale) && (
                  <small>Stale projects need a refresh before checking.</small>
                )}
              </div>
            </section>
          </aside>
        )}
        <main>
          {scope && (
            <CleanupChoice
              paths={scope.paths}
              close={() => setScope(undefined)}
              choose={(m) => {
                setScope(undefined);
                inspect(m, scope.ids);
              }}
            />
          )}
          {job && (
            <div className="job" role="status">
              <progress />
              {job}
            </div>
          )}
          {plan && !busy && (
            <Report
              plan={plan}
              close={() => setPlan(undefined)}
              begin={() => {
                setCleanup({
                  ids: plan.projects.map((p) => p.id),
                  mode: plan.mode,
                });
                setPlan(undefined);
              }}
            />
          )}
          {cleanup && (
            <Cleanup
              {...cleanup}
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
                  {active.root.folders
                    ? "Folder projects included"
                    : "Git only"}{" "}
                  · {active.root.nested ? "Nested enabled" : "Nested disabled"}{" "}
                  · {active.last.outcome} {active.last.message}
                </small>
              </span>
              {active.last.outcome !== "complete" && (
                <button disabled={busy} onClick={() => scan(root)}>
                  Retry
                </button>
              )}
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
              <button
                disabled={busy}
                onClick={() => forgetDialog.current?.showModal()}
              >
                Forget root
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
                Choose a folder to discover Git projects and search their
                READMEs. Your files stay on this device.
              </p>
              <button
                className="primary"
                onClick={choose}
                disabled={!ready || busy}
              >
                <FolderPlus />
                Add a root
              </button>
            </div>
          ) : (
            <div className="columns">
              <section className="results">
                {" "}
                {(comparing || browsingOlder) && (
                  <div className="library-title">
                    <div>
                      <h2>{comparing ? "Duplicates" : "Older projects"}</h2>
                      <span>{comparing
                        ? rows.length+" checkouts · "+comparisons.length+(comparisons.length===1?" origin":" origins")
                        : rows.length+(rows.length===1?" project":" projects")+" · Oldest first"}</span>
                    </div>
                    {comparing ? <button data-testid="older-only" aria-pressed={olderOnly} onClick={()=>showView("duplicates",olderOnly ? "" : "older")}><Clock3/>Older only</button>
                      : <button onClick={()=>setSettings(true)} title="Change age threshold"><Clock3/>{months}+ {months===1?"month":"months"}</button>}
                    <small>{comparing ? "Shared origins in these results. Contents may differ." : "Ordered by the latest file write or commit. Copies can change dates."}</small>
                  </div>
                )}
                <div className="review selection">
                  <button
                    data-testid="select-all"
                    disabled={
                      locked ||
                      !selectable.length ||
                      selectable.every((r) => batch[r.candidate.id])
                    }
                    onClick={() => {
                      setPart(0);
                      setBatch(
                        Object.fromEntries(
                          selectable.map((r) => [
                            r.candidate.id,
                            r.candidate.path,
                          ]),
                        ),
                      );
                    }}
                  >
                    Select all ({selectable.length})
                  </button>
                  {ids.length > 0 ? (
                    <>
                      <span data-testid="selected-count">
                        {ids.length} selected
                      </span>
                      <button disabled={!!job} onClick={() => setBatch({})}>
                        Clear
                      </button>
                      {ids.length > 32 && (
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
                      <button
                        data-testid="batch-cleanup"
                        disabled={locked || !subset.length}
                        onClick={() =>
                          review(
                            subset,
                            subset.map((key) => batch[key]),
                          )
                        }
                      >
                        Review cleanup…
                      </button>
                      <button
                        data-testid="batch-archive"
                        disabled={locked}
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
                      {rows.length > selectable.length
                        ? "Stale projects excluded"
                        : "Select projects to review cleanup or archives"}
                    </small>
                  )}
                </div>
                {(comparing || browsingOlder) && !rows.length ? (
                  <div className="library-empty">
                    {comparing ? <Copy/> : <Clock3/>}
                    <h3>{busy || background ? "Checking projects…" : olderOnly ? "No older copies found" : comparing ? "No shared origins found" : "No older projects found"}</h3>
                    <p>{comparing ? "A group needs two checked projects with the same origin in these results." : "Only dated, dormant projects appear here."} {checkedCount < results.length && "Some projects are still unchecked."}</p>
                    <button onClick={()=> olderOnly ? showView("duplicates") : showView("")}>{olderOnly ? "Show all copies" : "Back to grid"}</button>
                  </div>
                ) : comparing ? (
                  <DuplicateList groups={comparisons} observed={observed} selected={id} batch={batch} locked={locked} checkbox={checkbox}
                    onOpen={row=>{select(row.candidate.id);setInspector(true);}}
                    onGroup={members=>{
                      if(locked) return;
                      const next={...batch};
                      const remove=members.every(r=>batch[r.candidate.id]);
                      for(const r of members) {
                        if(remove) delete next[r.candidate.id];
                        else if(visible.has(r.candidate.id)) next[r.candidate.id]=r.candidate.path;
                      }
                      setBatch(next); setPart(0);
                    }}/>
                ) : browsingOlder ? (
                  <div className="age-list" key={queryKey}>
                    {rows.map(row=>{
                      const key=row.candidate.id;
                      const item=observed[key];
                      const a=item.activity;
                      const latest=lastSignal(a);
                      const copies=groups.get(item.git.origin ?? "");
                      return <div className="age-row" key={key}>
                        {checkbox(row)}
                        <button className="card" data-checkout={key} aria-pressed={id===key} onClick={()=>{select(key);setInspector(true);}} title={row.candidate.path}>
                          <span className="age-name"><strong>{name(row.candidate.path)}</strong>
                          {item.protected && <ShieldCheck aria-label="Protected"/>}
                          {localWork(item) && <em>{matches(row,"changes")?"Changes":"Local work"}</em>}</span>
                          <span className="age-date">{date(latest)}</span>
                          <span className="age-path">{row.candidate.path}</span>
                          <span className="age-source">{latest===a.last_write?"File write":"Commit"}</span>
                        </button>
                        {copies && <button className="age-compare" title="Compare all matching checkouts" onClick={()=>{showView(item.git.origin!);select(key);}}><Copy/>{copies.length} copies</button>}
                      </div>;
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
                        <div className="compare-row" key={item.id}>
                          {checkbox(row)}
                          <button
                            data-testid="compare-copy"
                            aria-pressed={id === item.id}
                            onClick={() => {
                              select(item.id);
                              setInspector(true);
                            }}
                          >
                            <strong>{name(row.candidate.path)}</strong>
                            <code>{row.candidate.path}</code>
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
                      <div className="choice" key={row.candidate.id}>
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
                          {groups.has(observed[row.candidate.id]?.git.origin ?? "") && (
                            <span className="copy-count" title="Checkouts with this origin"><Copy/>{groups.get(observed[row.candidate.id]?.git.origin ?? "")?.length}</span>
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
                              setRating("");
                              setFinding(finding === n.key ? "" : n.key);
                              setBatch({});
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
                    <article ref={inspectorRef}>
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
                      <div className="review-actions">
                        <button
                          disabled={
                            busy ||
                            !!job ||
                            p.stale ||
                            !!observed[id]?.protected
                          }
                          data-testid="review-cleanup"
                          onClick={() => review([id], [p.candidate.path])}
                        >
                          Review cleanup…
                        </button>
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
                      {canCompare && (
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
                      {observed[id] && <GitEvidence item={observed[id]} />}
                      <div className="activity">
                        <b>Activity</b>
                        <span>
                          {validWindow
                            ? months + " months"
                            : "Choose 1–120 months"}
                        </span>
                      </div>
                      {reports[id] && !busy && (
                        <Evidence
                          report={reports[id]}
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
                        <dt>Roots</dt>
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
            if (next.months !== months) invalidate();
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
          {roots.length} {roots.length === 1 ? "root" : "roots"}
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
                  <button
                    disabled={!roots.length}

                    onClick={() => scan(root)}
                  >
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
          Include standalone README folders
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
        <h2>Forget this root?</h2>
        <code>{active?.root.path}</code>
        <p>
          Projects exclusive to this root will disappear from the catalog. All
          files remain in place.
        </p>
        <div className="bar">
          <button onClick={() => forgetDialog.current?.close()}>Cancel</button>
          <button className="primary" onClick={forget}>
            Forget root
          </button>
        </div>
      </dialog>
    </>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
