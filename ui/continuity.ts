import type { Project } from "./main";

export type Batch = Record<string, string>;

// Once a selection leaves the scope it cannot return on its own, even if
// that checkout reappears in a later generation.
export function reconcile(batch: Batch, rows: Project[]) {
  const live = new Map(
    rows.filter((r) => !r.stale).map((r) => [r.candidate.id, r.candidate.path]),
  );
  const removed = Object.keys(batch).filter((id) => live.get(id) !== batch[id]);
  return { removed, live };
}

// Only unvisited projects can join a continuation. Declined or failed
// choices stay in the user's selection for a separate, deliberate review.
export function remainingQueue(
  queue: string[],
  visible: string[],
  current: string[],
) {
  const eligible = new Set(visible);
  for (const key of current) eligible.delete(key);
  return queue.filter((key) => eligible.has(key));
}

type Entry = { id: string; checkout_id: string };
type Outcome = { entry: Entry; status: string };

export const cleanupSucceeded = (status: string) =>
  ["quarantined", "deleted", "recycled", "already_absent"].includes(status);

// Keep projects with declined, skipped or failed outputs available for review.
// An empty receipt is never proof of completion.
export function completedProjects(entries: Entry[], items: Outcome[]) {
  const moved = new Map(
    items
      .filter((item) => cleanupSucceeded(item.status))
      .map((item) => [item.entry.id, item.entry.checkout_id]),
  );
  const completed = new Set(entries.map((e) => e.checkout_id));
  for (const entry of entries)
    if (moved.get(entry.id) !== entry.checkout_id)
      completed.delete(entry.checkout_id);
  return completed;
}
