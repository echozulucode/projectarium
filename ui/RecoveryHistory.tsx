import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FolderOpen, X } from "lucide-react";
import { size } from "./SpaceReceipt";

type Move = {
  id: string;
  operation_id: string;
  object_id: string;
  source: string;
  destination: string;
  finished: number;
  bytes: number;
  available: boolean;
  directory: boolean;
};
type Deletion = {
  id: string;
  operation_id: string;
  source: string;
  finished: number;
  bytes: number;
  reclaimed: number;
  directory: boolean;
  recycled?: boolean;
};
type Results = { moves: Move[]; deletions?: Deletion[]; incomplete: number };

export function OpenLocation({
  item,
}: {
  item: Move | { id: string; sha256: string };
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const archive = "sha256" in item;
  async function open() {
    setError("");
    setBusy(true);
    try {
      if ("sha256" in item)
        await invoke("open_archive_folder", {
          id: item.id,
          sha256: item.sha256,
        });
      else
        await invoke("open_cleanup_folder", {
          operationId: item.operation_id,
          id: item.id,
          objectId: item.object_id,
        });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <button
        data-testid={archive ? "open-archive" : "open-cleanup"}
        disabled={busy}
        onClick={open}
      >
        <FolderOpen />
        {busy
          ? "Checking…"
          : archive
            ? "Open archive folder"
            : item.directory
              ? "Open moved folder"
              : "Open containing folder"}
      </button>
      {error && <p role="alert">{error}</p>}
    </>
  );
}

export function HistorySearch({
  query,
  change,
}: {
  query: string;
  change: (s: string) => void;
}) {
  return (
    <input
      type="search"
      autoFocus
      className="history-search"
      data-testid="history-search"
      placeholder="Search by project or path"
      aria-label="Search by project or path"
      value={query}
      onChange={(e) => change(e.currentTarget.value)}
    />
  );
}
export function matchesPath(
  query: string,
  item: { source: string; destination: string },
) {
  return [item.source, item.destination].some((path) =>
    path.toLowerCase().includes(query.trim().toLowerCase()),
  );
}

export function CleanupHistory({ close }: { close: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [result, setResult] = useState<Results>();
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  useEffect(() => {
    ref.current?.showModal();
    invoke<Results>("cleanup_history")
      .then(setResult)
      .catch((e) => setError(String(e)));
  }, []);
  const visible = result?.moves.filter((item) => matchesPath(query, item));
  const deleted = (result?.deletions ?? []).filter((item) =>
    matchesPath(query, { source: item.source, destination: "" }),
  );
  return (
    <dialog
      className="report archive"
      ref={ref}
      onClose={close}
      aria-label="Cleanup history"
    >
      <div className="bar">
        <h2>Cleanup history</h2>
        <button data-testid="cleanup-history-close" onClick={close}>
          <X />
          Close
        </button>
      </div>
      <HistorySearch query={query} change={setQuery} />
      {error ? (
        <p role="alert">{error}</p>
      ) : (
        !result && <p role="status">Reading cleanup receipts…</p>
      )}
      {!!result?.incomplete && (
        <p role="alert">
          Incomplete or unreadable receipts skipped ({result.incomplete})
        </p>
      )}
      {visible?.length === 0 && !deleted.length && (
        <p>
          {result?.moves.length || result?.deletions?.length
            ? "No matching cleanups."
            : "No cleanups yet."}
        </p>
      )}
      {deleted.map((item) => (
        <section
          data-testid="cleanup-deletion"
          className="inspection"
          key={item.operation_id + item.id}
        >
          <h3>{item.source.split(/[\\/]/).slice(-2).join(" / ")}</h3>
          <p>
            Cleaned {new Date(item.finished * 1000).toLocaleString()} ·{" "}
            {item.recycled
              ? size(item.bytes) +
                " · In the Recycle Bin, restore it from there"
              : size(item.reclaimed || item.bytes) +
                " reclaimed · Deleted permanently"}
          </p>
          <dl>
            <dt>Original</dt>
            <dd>
              <code>{item.source}</code>
            </dd>
          </dl>
        </section>
      ))}
      {visible?.map((item) => (
        <section
          data-testid="cleanup-move"
          className="inspection"
          key={item.operation_id + item.id}
        >
          <h3>{item.source.split(/[\\/]/).slice(-2).join(" / ")}</h3>
          <p>
            Moved {new Date(item.finished * 1000).toLocaleString()} ·{" "}
            {size(item.bytes)}
          </p>
          <dl>
            <dt>Original</dt>
            <dd>
              <code>{item.source}</code>
            </dd>
            <dt>Quarantine</dt>
            <dd>
              <code>{item.destination}</code>
            </dd>
          </dl>
          {item.available ? (
            <OpenLocation item={item} />
          ) : (
            <p>Location unavailable or identity unverified.</p>
          )}
        </section>
      ))}
    </dialog>
  );
}
