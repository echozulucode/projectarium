import { useState } from "react";
import { CircleAlert } from "lucide-react";
import { IndexingDetails, type Counters } from "./IndexingDetails";

export type Problem = { key: string; text: string };

// One number for the whole indexing pass: finding projects, checking their
// activity and Git hints, then measuring build output. Each stage counts for
// a share of the ring; finished stages count in full.
export function indexingPercent(stages: [number, number, number][]) {
  let weight = 0,
    done = 0;
  for (const [share, finished, total] of stages) {
    weight += share;
    done += total > 0 ? (share * Math.min(finished, total)) / total : share;
  }
  return weight ? Math.floor((100 * done) / weight) : 100;
}

// A ring that fills clockwise from the top, like a clock hand, around the
// whole-number percentage.
function Ring({ percent, problems }: { percent: number; problems: number }) {
  const r = 22;
  const length = 2 * Math.PI * r;
  return (
    <svg
      className={"ring" + (problems ? " warn" : "")}
      viewBox="0 0 56 56"
      role="img"
      aria-label={percent + "% indexed"}
    >
      <circle className="track" cx="28" cy="28" r={r} />
      <circle
        className="fill"
        cx="28"
        cy="28"
        r={r}
        strokeDasharray={length}
        strokeDashoffset={length * (1 - percent / 100)}
        transform="rotate(-90 28 28)"
      />
      <text x="28" y="28" dominantBaseline="central" textAnchor="middle">
        {percent}
        <tspan className="unit">%</tspan>
      </text>
    </svg>
  );
}

export function IndexingPanel({
  percent,
  stage,
  lines,
  coverage,
  problems,
  counters,
  pending,
}: {
  percent: number;
  stage: string;
  lines: string[];
  coverage: string;
  problems: Problem[];
  counters?: Counters;
  /** Projects changed since their last check, waiting for the next scan. */
  pending?: { count: number; busy: boolean; check: () => void };
}) {
  const [open, setOpen] = useState(false);
  return (
    <section className="indexing" data-testid="indexing" aria-live="polite">
      <div className="indexing-head">
        <Ring percent={percent} problems={problems.length} />
        <div>
          {/* Two lines are always reserved for the stage, so a longer
              stage or larger text never moves the rows below. */}
          <b data-testid="indexing-stage" title={stage}>
            {stage}
          </b>
          {/* A fixed number of lines keeps the side pane from resizing. */}
          {Array.from({ length: 4 }, (_, i) => (
            <small key={i} title={lines[i]}>
              {lines[i] ?? ""}
            </small>
          ))}
          <small className="library-progress" data-testid="coverage">
            {coverage}
          </small>
        </div>
      </div>
      {/* The pending and problem rows keep their space while empty, so
          background changes never move the locations below. */}
      <div
        className="indexing-pending"
        data-testid={pending?.count ? "pending-row" : undefined}
        style={{ visibility: pending?.count ? "visible" : "hidden" }}
        aria-hidden={!pending?.count}
      >
        <small title="Changed since the last check. Saved results stay until the next scheduled scan.">
          {pending?.count ?? 0} changed · next scan
        </small>
        <button
          data-testid="check-pending"
          disabled={!pending?.count || pending.busy}
          title="Check changed projects now"
          onClick={pending?.check}
        >
          Check now
        </button>
      </div>
      {problems.length === 0 ? (
        <div className="indexing-problems" aria-hidden style={{ visibility: "hidden" }}>
          <summary>
            <CircleAlert />0 problems
          </summary>
        </div>
      ) : (
        <details
          className="indexing-problems"
          data-testid="indexing-problems"
          open={open}
          onToggle={(e) => setOpen((e.target as HTMLDetailsElement).open)}
        >
          <summary>
            <CircleAlert />
            {problems.length} {problems.length === 1 ? "problem" : "problems"}
          </summary>
          <ul>
            {problems.slice(0, 50).map((p) => (
              <li key={p.key}>{p.text}</li>
            ))}
            {problems.length > 50 && <li>And {problems.length - 50} more</li>}
          </ul>
        </details>
      )}
      {counters && <IndexingDetails last={counters} />}
    </section>
  );
}
