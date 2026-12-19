import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";

export type Counters = {
  dirs: number;
  readmes: number;
  git?: number;
  projects?: number;
  repositories?: number;
  folders?: number;
  workers?: number;
  first_ms?: number;
  git_ms?: number;
  publish_ms?: number;
  total_ms?: number;
  skipped?: number;
};

type Kind = {
  reused: number;
  measured: number;
  measured_ms: number;
  slowest_ms: number;
  failed: number;
  changed: number;
  expired: number;
  reported: number;
  forced: number;
};
type Metrics = {
  kinds: Record<string, Kind>;
  saved: [string, number, number][];
  git_calls: number;
  git_ms: number;
};

const seconds = (ms?: number) =>
  ms === undefined
    ? "—"
    : ms < 1000
      ? ms + " ms"
      : (ms / 1000).toFixed(1) + " s";
const names: Record<string, string> = {
  observe: "Activity and Git hints",
  output: "Build output sizes",
};

// Timings for the last pass of a location and for background checks in this
// session. Read only: opening it changes nothing.
export function IndexingDetails({ last }: { last: Counters }) {
  const [metrics, setMetrics] = useState<Metrics>();
  const [error, setError] = useState("");
  const load = () =>
    invoke<Metrics>("index_metrics")
      .then(setMetrics)
      .catch((e) => setError(String(e)));
  return (
    <details
      className="indexing-details"
      data-testid="indexing-details"
      onToggle={(e) => {
        if ((e.target as HTMLDetailsElement).open) void load();
      }}
    >
      <summary>Indexing details</summary>
      <dl>
        <dt>Last pass</dt>
        <dd data-testid="indexing-last">
          {last.projects ?? 0} projects ({last.repositories ?? 0} Git,{" "}
          {last.folders ?? 0} folders) in {seconds(last.total_ms)} · first
          result after {seconds(last.first_ms)}
        </dd>
        <dt>Work</dt>
        <dd>
          {last.dirs} folders visited · {last.git ?? 0} Git calls (
          {seconds(last.git_ms)} across {last.workers ?? 1} workers) ·{" "}
          {last.readmes} READMEs read · saving {seconds(last.publish_ms)}
          {last.skipped
            ? " · " +
              last.skipped +
              " linked or unreadable folders left out (not projects)"
            : ""}
        </dd>
        {metrics &&
          Object.entries(metrics.kinds).map(([kind, m]) => (
            <div key={kind} data-testid={"indexing-" + kind}>
              <dt>{names[kind] ?? kind}</dt>
              <dd>
                {m.reused} reused · {m.measured} measured (
                {seconds(
                  m.measured ? Math.round(m.measured_ms / m.measured) : 0,
                )}{" "}
                average, slowest {seconds(m.slowest_ms)}) · rechecked because{" "}
                changed {m.changed}, reported by the watcher {m.reported}, older
                than the limit {m.expired}, reindexed {m.forced}
                {m.failed ? " · " + m.failed + " unavailable" : ""}
              </dd>
            </div>
          ))}
        {metrics && (
          <>
            <dt>Saved</dt>
            <dd>
              {metrics.saved
                .map(
                  ([kind, n]) =>
                    n + " " + (names[kind.split(":")[0]] ?? kind).toLowerCase(),
                )
                .join(" · ") || "Nothing yet"}{" "}
              · {metrics.git_calls} Git calls this session
            </dd>
          </>
        )}
        {error && <dd role="alert">{error}</dd>}
      </dl>
    </details>
  );
}
