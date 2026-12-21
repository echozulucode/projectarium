import { invoke } from "./ipc";
import { useEffect, useRef, useState } from "react";
import { ArrowDownWideNarrow } from "lucide-react";
import { size } from "./SpaceReceipt";
import type { Project } from "./main";

type Sizes = Map<string, number>;
// Only Git checkouts have recognized build folders to measure.
const sized = (row: Project) =>
  !row.stale &&
  (row.candidate.kind === "git" || row.candidate.kind === "nested");

// Build output sizes are measured in the background for every project in the
// catalog. The engine reuses a saved size until the project changes, so a
// pass after a refresh is quick. A prior reading can still be shown and
// sorted during a recheck but never counts as completed work.
export function useOutputSizes(
  catalog: Project[] | undefined,
  epoch: number,
  enabled: boolean,
) {
  const [sizes, setSizes] = useState<Sizes>(new Map());
  const [previous, setPrevious] = useState<Sizes>(new Map());
  const [progress, setProgress] = useState("");
  const [ranked, setRanked] = useState(false);
  const [changed, setChanged] = useState(0);
  const known = useRef<Sizes>(new Map());
  // Projects whose size could not be measured, with the reason.
  const failures = useRef<Map<string, string>>(new Map());
  const [failed, setFailed] = useState<Map<string, string>>(new Map());
  // One long-lived queue per epoch. A new project list only adds work: it
  // must not cancel a measurement in flight, or a large project near the end
  // restarts every time the list refreshes and progress seems to stall.
  const queue = useRef<string[]>([]);
  const inFlight = useRef<Set<string>>(new Set());
  const invalidated = useRef(new Set<string>());
  const done = useRef(0);
  const run = useRef<{ live: boolean; token?: number } | undefined>(undefined);
  const [busyIds, setBusyIds] = useState<string[]>([]);
  const pending = useRef(false);
  // Sizes taken from saved estimates after a cleanup, not measured in this
  // session. They are measured again at the next scheduled scan.
  const [estimated, setEstimated] = useState<Set<string>>(new Set());

  const flush = () => {
    pending.current = false;
    const measured = new Map(known.current);
    setSizes(measured);
    setPrevious((old) => {
      if (!old.size) return old;
      const next = new Map(old);
      for (const id of measured.keys()) next.delete(id);
      return next.size === old.size ? old : next;
    });
    setFailed(new Map(failures.current));
    const left = queue.current.length + inFlight.current.size;
    setProgress(left ? done.current + " of " + (done.current + left) : "");
    setBusyIds([...inFlight.current]);
  };

  useEffect(() => {
    // A refresh rechecks every size; saved ones come back at once.
    const saved = known.current;
    setPrevious((old) => new Map([...old, ...saved]));
    known.current = new Map();
    invalidated.current.clear();
    setSizes(new Map());
    setFailed(new Map());
    setEstimated(new Set());
    failures.current = new Map();
    queue.current = [];
    done.current = 0;
    if (!enabled) return;
    const current = { live: true } as { live: boolean; token?: number };
    run.current = current;
    const timer = setInterval(() => current.live && pending.current && flush(), 300);
    return () => {
      current.live = false;
      clearInterval(timer);
      queue.current = [];
      inFlight.current = new Set();
      setProgress("");
      setBusyIds([]);
      if (current.token !== undefined)
        void invoke("cancel_sizes", { run: current.token }).catch(() => {});
    };
  }, [epoch, enabled]);

  useEffect(() => {
    const current = run.current;
    if (!enabled || !catalog || !current?.live) return;
    const liveIds = new Set(catalog.filter(sized).map((row) => row.candidate.id));
    setPrevious((old) => {
      const next = new Map([...old].filter(([id]) => liveIds.has(id)));
      return next.size === old.size ? old : next;
    });
    const waiting = new Set(queue.current);
    for (const row of catalog) {
      const id = row.candidate.id;
      if (
        sized(row) &&
        !known.current.has(id) &&
        !failures.current.has(id) &&
        !waiting.has(id) &&
        !inFlight.current.has(id)
      )
        queue.current.push(id);
    }
    if (!queue.current.length || current.token !== undefined) return;
    const worker = async () => {
      while (current.live && queue.current.length) {
        const id = queue.current.shift()!;
        inFlight.current.add(id);
        pending.current = true;
        let reason = "";
        const bytes = await invoke<number>("output_bytes", {
          run: current.token,
          id,
        }).catch((e) => {
          reason = String(e);
          return null;
        });
        if (!current.live) return;
        inFlight.current.delete(id);
        if (invalidated.current.delete(id)) {
          queue.current.push(id);
          continue;
        }
        if (bytes !== null && Number.isSafeInteger(bytes))
          known.current.set(id, bytes);
        else if (!/cancel/i.test(reason))
          failures.current.set(id, reason || "Unreadable size");
        done.current++;
      }
    };
    const start = async () => {
      if (current.token !== -1) return;
      current.token = -2; // asking for a run token
      current.token = await invoke<number>("begin_sizes");
      // Workers stay until the queue is empty; later lists add to it.
      for (;;) {
        await Promise.all([worker(), worker()]);
        if (!current.live || !queue.current.length) break;
      }
      if (current.live) {
        current.token = undefined;
        flush();
      }
    };
    current.token = -1; // starting
    // Let the project list and hints settle first.
    const timer = setTimeout(
      () =>
        void start().catch(() => {
          current.token = undefined;
        }),
      700,
    );
    return () => {
      clearTimeout(timer);
      // Not started yet: the next list starts it.
      if (current.token === -1) current.token = undefined;
    };
  }, [catalog, epoch, enabled, changed]);

  function drop(ids: string[]) {
    const saved: Sizes = new Map();
    for (const id of ids) {
      const reading = known.current.get(id);
      if (reading !== undefined) saved.set(id, reading);
      if (inFlight.current.has(id)) invalidated.current.add(id);
      known.current.delete(id);
      failures.current.delete(id);
    }
    setPrevious((old) => new Map([...old, ...saved]));
    setSizes(new Map(known.current));
    setFailed(new Map(failures.current));
    setEstimated((old) => {
      const next = new Set(old);
      for (const id of ids) next.delete(id);
      return next.size === old.size ? old : next;
    });
    setChanged((n) => n + 1);
  }
  // Show saved estimates (for example the remainder recorded from a cleanup
  // receipt) without measuring anything now.
  function assume(values: [string, number][]) {
    if (!values.length) return;
    for (const [id, bytes] of values) {
      if (inFlight.current.has(id)) continue;
      known.current.set(id, bytes);
      failures.current.delete(id);
    }
    setSizes(new Map(known.current));
    setFailed(new Map(failures.current));
    setEstimated((old) => new Set([...old, ...values.map(([id]) => id)]));
  }
  const reading = (id: string) => sizes.get(id) ?? previous.get(id);
  function compare(a: Project, b: Project) {
    return (reading(b.candidate.id) ?? -1) - (reading(a.candidate.id) ?? -1);
  }
  function label(id: string) {
    const bytes = reading(id);
    // No recognized build output: nothing worth a label.
    if (bytes === undefined || bytes === 0) return null;
    const saved = !sizes.has(id) || estimated.has(id);
    return (
      <span
        className="output-size"
        data-testid="output-size"
        data-saved={saved}
        title={
          (estimated.has(id) && sizes.has(id)
            ? "Saved estimate after cleanup. Measured again at the next scan. "
            : saved
              ? failed.has(id)
                ? "Last reading. Refresh failed. "
                : "Last reading. Checking again. "
              : "") +
          "Apparent size in recognized build folders, including protected files. Cleanup eligibility is checked separately."
        }
      >
        {saved ? "Saved" : "Output"} · {size(bytes)}
      </span>
    );
  }
  function controls(rows: Project[]) {
    if (!rows.some(sized)) return null;
    return (
      <>
        <button
          data-testid="sort-size"
          aria-pressed={ranked}
          onClick={() => setRanked(!ranked)}
          title="Sort by build folder size, largest first"
        >
          <ArrowDownWideNarrow />
          Largest first
        </button>
      </>
    );
  }
  return {
    ranked,
    compare,
    controls,
    label,
    drop,
    assume,
    sizing: !!progress,
    progress,
    reading,
    // Projects being measured right now.
    measuring: busyIds,
    // For the indexing ring: projects measured or failed, of those sizable.
    sizable: catalog?.filter(sized).length ?? 0,
    settled: (catalog ?? []).filter(
      (row) =>
        sized(row) &&
        (sizes.has(row.candidate.id) || failed.has(row.candidate.id)),
    ).length,
    failed,
  };
}
