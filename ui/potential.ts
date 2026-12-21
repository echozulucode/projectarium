// Most space (PA-I68): rank older projects by saved cleanup estimates.
// Display only: estimates never authorize a cleanup, and reading them
// starts no review. Deep clean includes the folders Clean offers, so the
// two scopes are alternatives and never added together.

export type CleanupPotential = {
  id: string;
  clean?: number | null;
  clean_checked?: number | null;
  deep?: number | null;
  deep_checked?: number | null;
  blocked: boolean;
  pending: boolean;
};

export type Scope = "Clean" | "Deep clean";
export type Section = "ranked" | "blocked" | "empty" | "unknown";

export type Estimate = {
  section: Section;
  /** Bytes for the one scope shown; absent when unknown or blocked. */
  bytes?: number;
  scope?: Scope;
  /** When the shown estimate was saved (Unix seconds). */
  checked?: number;
  /** Changed or cleaned since the estimate was saved. */
  pending: boolean;
};

const known = (n: number | null | undefined): n is number =>
  typeof n === "number" && Number.isFinite(n) && n >= 0;

/**
 * The one estimate shown for a project. A saved Deep clean review is the
 * larger scope and wins; otherwise the Clean estimate (a measurement from
 * this session, else the saved one). A Deep clean review that offered
 * nothing because of protected contents is "blocked".
 */
export function estimate(
  saved: CleanupPotential | undefined,
  live: number | undefined,
  changed = false,
): Estimate {
  const pending = !!saved?.pending || changed;
  if (saved?.blocked)
    return {
      section: "blocked",
      scope: "Deep clean",
      checked: saved.deep_checked ?? undefined,
      pending,
    };
  if (known(saved?.deep))
    return {
      section: saved.deep > 0 ? "ranked" : "empty",
      bytes: saved.deep,
      scope: "Deep clean",
      checked: saved.deep_checked ?? undefined,
      pending,
    };
  const clean = known(live) ? live : saved?.clean;
  if (known(clean))
    return {
      section: clean > 0 ? "ranked" : "empty",
      bytes: clean,
      scope: "Clean",
      checked: known(live) ? undefined : (saved?.clean_checked ?? undefined),
      pending,
    };
  return { section: "unknown", pending };
}

const order: Record<Section, number> = {
  ranked: 0,
  blocked: 1,
  empty: 2,
  unknown: 3,
};

/**
 * Largest estimate first; equal estimates put the longest-inactive project
 * first (`age` is the latest activity, smaller is older), then the path.
 * Blocked candidates follow, then projects where nothing was found, and
 * projects without an estimate come last.
 */
export function compareSpace(
  a: { estimate: Estimate; age: number | null; path: string },
  b: { estimate: Estimate; age: number | null; path: string },
): number {
  return (
    order[a.estimate.section] - order[b.estimate.section] ||
    (b.estimate.bytes ?? -1) - (a.estimate.bytes ?? -1) ||
    (a.age ?? Infinity) - (b.age ?? Infinity) ||
    (a.path < b.path ? -1 : a.path > b.path ? 1 : 0)
  );
}

/** The total of the shown estimates: one scope per project, never both. */
export function total(estimates: Estimate[]): number {
  return estimates.reduce(
    (sum, e) => sum + (e.section === "ranked" ? (e.bytes ?? 0) : 0),
    0,
  );
}
