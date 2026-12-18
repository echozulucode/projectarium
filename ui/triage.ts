import type { Assessment, Observation, Project } from "./main";

export function lastSignal(a: Assessment | undefined): number | null {
  return Math.max(a?.last_write ?? 0, a?.last_commit ?? 0) || null;
}

export function ageSignal(a: Assessment | undefined): number | null {
  const date = lastSignal(a);
  if (date !== null) return date;
  // The backend supplies a folder estimate only after a complete path check.
  // Never treat it as a source write or let it override a real signal.
  if (
    !a ||
    a.recent_paths !== 0 ||
    a.rating === "unknown" ||
    a.confidence === "unknown"
  )
    return null;
  return a.folder_modified ?? null;
}

export function isOlder(a: Assessment | undefined): boolean {
  if (
    !a ||
    a.recent_paths !== 0 ||
    a.confidence === "unknown" ||
    (a.rating !== "dormant" && a.rating !== "review")
  )
    return false;
  const latest = ageSignal(a);
  return latest !== null && latest < a.since;
}

type Group = { key: string; items: Project[]; total: number };

function priority({ activity, git }: Observation): number {
  if (activity.staged || activity.unstaged || activity.untracked) return 0;
  if (git.stashes || git.local_commits || git.missing_upstream) return 1;
  return 2;
}

// Use a fixed ordering independent of the machine's language or input order.
function compareText(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

export function duplicateGroups(
  results: Project[],
  observed: Record<string, Observation>,
  olderOnly: boolean,
): Group[] {
  const groups = new Map<string, Group>();
  const seen = new Set<string>();
  for (const project of results) {
    const id = project.candidate.id;
    const observation = observed[id];
    if (
      project.stale ||
      seen.has(id) ||
      observation?.id !== id ||
      observation.activity.id !== id ||
      observation.git.remote !== "origin"
    )
      continue;
    const key = observation.git.origin;
    // Only the opaque HMAC returned by discovery can be used as a group key.
    if (!key || !/^[0-9a-f]{64}$/.test(key)) continue;
    seen.add(id);

    let group = groups.get(key);
    if (!group) {
      group = { key, items: [], total: 0 };
      groups.set(key, group);
    }
    // Count distinct current matches before applying the optional age filter.
    group.total++;
    if (!olderOnly || isOlder(observation.activity)) group.items.push(project);
  }

  function compare(a: Project, b: Project): number {
    const left = observed[a.candidate.id];
    const right = observed[b.candidate.id];
    const tier = priority(left) - priority(right);
    if (tier) return tier;
    const first = ageSignal(left.activity) ?? Infinity;
    const second = ageSignal(right.activity) ?? Infinity;
    if (first !== second) return first - second;
    return (
      compareText(a.candidate.path, b.candidate.path) ||
      compareText(a.candidate.id, b.candidate.id)
    );
  }

  const visible = [...groups.values()].filter(
    (group) => group.total >= 2 && group.items.length > 0,
  );
  for (const group of visible) group.items.sort(compare);
  return visible.sort((a, b) => compare(a.items[0], b.items[0]));
}
