import { KeeperButton } from "./Keeper";
import { isOlder } from "./triage";
import type { ReactNode } from "react";
import { Copy, ShieldCheck } from "lucide-react";
import type { Observation, Project } from "./main";
import "./duplicates.css";

type Props = {
  outputLabel: (id: string) => ReactNode;
  keeperIds: Set<string>;
  canDesignate: (row: Project) => boolean;
  onChoose: (row: Project) => void;
  groups: { key: string; items: Project[]; total: number }[];
  observed: Record<string, Observation>;
  selected: string;
  checkbox: (row: Project) => ReactNode;
  onOpen: (row: Project) => void;
  onGroup: (rows: Project[]) => void;
  locked: boolean;
  batch: Record<string, string>;
};

const dates = new Intl.DateTimeFormat(undefined, {
  year: "numeric",
  month: "short",
  day: "numeric",
});
function date(seconds: number | null | undefined) {
  return seconds == null ? "Unknown" : dates.format(seconds * 1000);
}
function status(item: Observation | undefined) {
  if (!item) return "Status unknown";
  const { staged, unstaged, untracked } = item.activity;
  const flags = [staged, unstaged, untracked];
  if (flags.some(Boolean)) return "Possible changes";
  return flags.includes(null) ? "Status unknown" : "No changes detected";
}
const folder = (row: Project) => row.candidate.path.split(/[\\/]/).pop();

export function DuplicateList({
  groups,
  outputLabel,
  keeperIds,
  canDesignate,
  onChoose,
  observed,
  selected,
  checkbox,
  onOpen,
  onGroup,
  locked,
  batch,
}: Props) {
  return (
    <div className="duplicates">
      {groups.map(({ key, items, total }) => {
        const selectable = items.filter(
          (row) => !row.stale && !keeperIds.has(row.candidate.id),
        );
        const all =
          selectable.length > 0 &&
          selectable.every((row) => batch[row.candidate.id]);
        const copies = items.map((row) => {
          const item = row.stale ? undefined : observed[row.candidate.id];
          return { row, item, state: status(item) };
        });
        const changed = copies.filter(
          (c) => c.state === "Possible changes",
        ).length;
        const unknown = copies.filter(
          (c) => c.state === "Status unknown",
        ).length;
        return (
          <section
            className="duplicate-group"
            key={key}
            data-testid="duplicate-group"
          >
            <div className="duplicate-heading">
              <Copy size={16} aria-hidden />
              <div>
                <strong>
                  {items.length !== total ? items.length + " of " : ""}
                  {total} checkouts
                </strong>
                <small>
                  {changed} with possible changes
                  {unknown > 0 && " · " + unknown + " unknown"}
                  {items.length !== total && " among shown"}
                </small>
              </div>
              <button
                data-testid="group-select"
                disabled={locked || !selectable.length}
                onClick={() => onGroup(selectable)}
              >
                {all ? "Deselect" : "Select"}{" "}
                {items.length === total ? "group" : "shown"}
              </button>
            </div>
            {copies.map(({ row, item, state }) => {
              const { id, path } = row.candidate;
              return (
                <div className="duplicate-row" data-folder-id={id} key={id}>
                  {checkbox(row)}
                  <button
                    className="duplicate-copy"
                    data-testid="duplicate-copy"
                    data-checkout={id}
                    title={path}
                    aria-pressed={selected === id}
                    onClick={() => onOpen(row)}
                  >
                    <span className="duplicate-name">
                      <strong>
                        <bdi>{folder(row)}</bdi>
                      </strong>
                      {outputLabel(id)}
                      {isOlder(item?.activity) && (
                        <span className="age-flag">Older</span>
                      )}
                      {row.stale && <span>Stale</span>}
                      {item?.protected && (
                        <span>
                          <ShieldCheck />
                          Protected
                        </span>
                      )}
                    </span>
                    <code>
                      <bdi>{path}</bdi>
                    </code>
                    <span className="duplicate-dates">
                      <span>
                        Last write{" "}
                        <strong>{date(item?.activity.last_write)}</strong>
                      </span>
                      <span>
                        Last commit{" "}
                        <strong>{date(item?.activity.last_commit)}</strong>
                      </span>
                    </span>
                    <span className="duplicate-signals">
                      <span
                        className={
                          state === "Possible changes" ? "attention" : ""
                        }
                      >
                        {state}
                      </span>
                      {item?.git.stashes !== 0 && (
                        <span>Stashes {item?.git.stashes ?? "Unknown"}</span>
                      )}
                      {item?.git.local_commits !== 0 && (
                        <span title="Commits outside local remote-tracking refs">
                          Local commits {item?.git.local_commits ?? "Unknown"}
                        </span>
                      )}
                      {item?.git.missing_upstream !== 0 && (
                        <span>
                          Missing upstreams{" "}
                          {item?.git.missing_upstream ?? "Unknown"}
                        </span>
                      )}
                    </span>
                  </button>
                  {canDesignate(row) && (
                    <KeeperButton
                      row={row}
                      active={keeperIds.has(id)}
                      disabled={locked}
                      onChoose={onChoose}
                    />
                  )}
                </div>
              );
            })}
          </section>
        );
      })}
    </div>
  );
}
