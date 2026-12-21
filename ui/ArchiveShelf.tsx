import React, { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "./ipc";
import {
  Archive,
  ChevronRight,
  Download,
  File,
  Folder,
  FolderOpen,
  RefreshCw,
  Search,
} from "lucide-react";
import { size } from "./SpaceReceipt";
import "./shelf.css";

export type ShelfArchive = {
  id: string;
  name: string;
  relative: string;
  bundle: boolean;
  source?: string | null;
  bytes: number;
  modified: number;
  files?: number | null;
  unpacked?: number | null;
  offline: boolean;
  private: number;
  problem?: string | null;
};
type ShelfFile = {
  path: string;
  directory: boolean;
  bytes: number;
  packed: number;
  modified?: string | null;
};
type Listing = { location: string; archives: ShelfArchive[]; dropped: number };
type Contents = { archive: ShelfArchive; files: ShelfFile[] };
type Match = {
  archive: ShelfArchive;
  named: boolean;
  files: ShelfFile[];
  more: number;
};
type Preview = {
  path: string;
  bytes: number;
  text?: string | null;
  truncated: boolean;
};
type Row = { name: string; path: string; directory: boolean; file?: ShelfFile };

const date = (seconds: number) =>
  new Date(seconds * 1000).toLocaleDateString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });

// The children of one folder, including folders a ZIP only implies.
function children(files: ShelfFile[], folder: string): Row[] {
  const rows = new Map<string, Row>();
  for (const f of files) {
    if (!f.path.startsWith(folder) || f.path === folder) continue;
    const rest = f.path.slice(folder.length);
    const cut = rest.indexOf("/");
    if (cut >= 0 && cut < rest.length - 1) {
      const name = rest.slice(0, cut);
      if (!rows.has(name))
        rows.set(name, {
          name,
          path: folder + name + "/",
          directory: true,
        });
    } else {
      const name = cut >= 0 ? rest.slice(0, cut) : rest;
      const existing = rows.get(name);
      if (!existing || !existing.file)
        rows.set(name, {
          name,
          path: f.path,
          directory: f.directory,
          file: f.directory ? undefined : f,
        });
    }
  }
  return [...rows.values()].sort(
    (a, b) =>
      Number(b.directory) - Number(a.directory) || a.name.localeCompare(b.name),
  );
}

export function ArchiveShelf() {
  const [listing, setListing] = useState<Listing>();
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<Match[]>();
  const [selected, setSelected] = useState("");
  const [contents, setContents] = useState<Contents>();
  const [folder, setFolder] = useState("");
  const [filter, setFilter] = useState("");
  const [preview, setPreview] = useState<Preview & { archive: string }>();
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const searchRun = useRef(0);

  async function load() {
    setBusy(true);
    try {
      const next = await invoke<Listing>("shelf");
      setListing(next);
      setError("");
      if (selected && !next.archives.some((a) => a.id === selected)) {
        setSelected("");
        setContents(undefined);
        setPreview(undefined);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  // ZIPs are moved in and out by hand: look again when the window returns.
  useEffect(() => {
    void load();
    const again = () => void load();
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, []);

  useEffect(() => {
    const words = query.trim();
    const run = ++searchRun.current;
    if (!words) {
      setMatches(undefined);
      return;
    }
    const timer = setTimeout(() => {
      invoke<Match[]>("shelf_search", { query: words })
        .then((m) => run === searchRun.current && setMatches(m))
        .catch((e) => run === searchRun.current && setError(String(e)));
    }, 200);
    return () => clearTimeout(timer);
  }, [query, listing]);

  async function open(id: string, at = "") {
    setSelected(id);
    setFolder(at);
    setFilter("");
    setPreview(undefined);
    setNote("");
    if (contents?.archive.id === id) return;
    setContents(undefined);
    try {
      setContents(await invoke<Contents>("shelf_files", { id }));
    } catch (e) {
      setError(String(e));
      void load();
    }
  }
  async function show(archive: string, entry: string) {
    setNote("");
    try {
      const p = await invoke<Preview>("shelf_preview", { id: archive, entry });
      setPreview({ ...p, archive });
    } catch (e) {
      setNote(String(e));
    }
  }
  async function save(archive: string, entry: string) {
    setNote("");
    try {
      const bytes = await invoke<number | null>("shelf_extract", {
        id: archive,
        entry,
      });
      if (bytes != null) setNote("Saved a copy (" + size(bytes) + ").");
    } catch (e) {
      setNote(String(e));
    }
  }
  async function reveal(id?: string) {
    try {
      await invoke("open_shelf_folder", { id: id ?? null });
    } catch (e) {
      setError(String(e));
    }
  }

  const archives = listing?.archives ?? [];
  const total = archives.reduce((sum, a) => sum + a.bytes, 0);
  const current = contents?.archive.id === selected ? contents : undefined;
  const rows = useMemo(() => {
    if (!current) return [];
    const words = filter.trim().toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return children(current.files, folder);
    return current.files
      .filter(
        (f) =>
          !f.directory && words.every((w) => f.path.toLowerCase().includes(w)),
      )
      .slice(0, 500)
      .map((f) => ({ name: f.path, path: f.path, directory: false, file: f }));
  }, [current, folder, filter]);
  const crumbs = folder.split("/").filter(Boolean);

  const archiveButton = (a: ShelfArchive) => (
    <button
      key={a.id}
      data-testid="shelf-archive"
      data-archive={a.id}
      className={"shelf-archive" + (a.id === selected ? " active" : "")}
      title={a.relative}
      onClick={() => void open(a.id)}
    >
      <Archive />
      <span>
        <b>{a.name}</b>
        <small>
          {size(a.bytes)}
          {a.files != null &&
            " · " + a.files.toLocaleString() + " items"} · {date(a.modified)}
          {a.bundle && " · Made here"}
        </small>
        {a.problem && <small className="shelf-problem">{a.problem}</small>}
      </span>
    </button>
  );

  return (
    <section className="shelf" data-testid="archive-shelf">
      <div className="library-title">
        <div>
          <h2>Archive</h2>
          <span data-testid="shelf-count">
            {archives.length} {archives.length === 1 ? "ZIP" : "ZIPs"} ·{" "}
            {size(total)}
          </span>
          <small title={listing?.location}>
            ZIP files in the archive folder. Drop ZIPs in or move them out by
            hand; this list follows the folder.
          </small>
        </div>
        <button
          data-testid="shelf-refresh"
          disabled={busy}
          onClick={() => void load()}
        >
          <RefreshCw /> Refresh
        </button>
        <button data-testid="shelf-open-folder" onClick={() => void reveal()}>
          <FolderOpen /> Open archive folder
        </button>
      </div>
      <label className="shelf-search">
        <Search />
        <input
          type="search"
          data-testid="shelf-search"
          placeholder="Search file names in every archive"
          aria-label="Search file names in every archive"
          value={query}
          onChange={(e) => setQuery(e.currentTarget.value)}
        />
      </label>
      {error && (
        <p role="alert">
          <span>{error}</span>
          <button onClick={() => setError("")}>Dismiss</button>
        </p>
      )}
      <div className="shelf-columns">
        <div className="shelf-list" data-testid="shelf-list">
          {!listing ? (
            <p className="library-empty">Reading the archive folder…</p>
          ) : matches ? (
            matches.length ? (
              matches.map((m) => (
                <div key={m.archive.id} className="shelf-match">
                  {archiveButton(m.archive)}
                  {m.files.map((f) => (
                    <button
                      key={f.path}
                      data-testid="shelf-hit"
                      className="shelf-hit"
                      title={f.path}
                      onClick={() => {
                        const cut = f.path.lastIndexOf("/", f.path.length - 2);
                        void open(m.archive.id, f.path.slice(0, cut + 1)).then(
                          () => {
                            if (!f.directory) void show(m.archive.id, f.path);
                          },
                        );
                      }}
                    >
                      {f.directory ? <Folder /> : <File />}
                      <span>{f.path}</span>
                    </button>
                  ))}
                  {m.more > 0 && (
                    <small className="shelf-more">
                      {m.more.toLocaleString()} more matches. Add a word to
                      narrow the search.
                    </small>
                  )}
                </div>
              ))
            ) : (
              <p className="library-empty" data-testid="shelf-no-match">
                No file names match.
              </p>
            )
          ) : archives.length ? (
            archives.map(archiveButton)
          ) : (
            <div className="library-empty" data-testid="shelf-empty">
              <Archive size={36} />
              <h3>No archives yet</h3>
              <p>
                Archived projects appear here. You can also drop ZIP files into
                the archive folder.
              </p>
            </div>
          )}
        </div>
        <div className="shelf-detail" data-testid="shelf-detail">
          {!selected ? (
            <p className="library-empty">
              Choose an archive to look inside it.
            </p>
          ) : !current ? (
            <p className="library-empty">Reading the file list…</p>
          ) : (
            <>
              <div className="shelf-head">
                <div>
                  <h3>{current.archive.name}</h3>
                  <small>
                    {current.archive.relative}
                    {current.archive.source &&
                      " · from " + current.archive.source}
                    {current.archive.unpacked != null &&
                      " · " + size(current.archive.unpacked) + " unpacked"}
                    {current.archive.private > 0 &&
                      " · " +
                        current.archive.private +
                        (current.archive.private === 1
                          ? " private file"
                          : " private files") +
                        " kept beside the ZIP"}
                  </small>
                </div>
                <button
                  data-testid="shelf-reveal"
                  onClick={() => void reveal(current.archive.id)}
                >
                  <FolderOpen /> Show in folder
                </button>
              </div>
              <input
                type="search"
                className="shelf-filter"
                data-testid="shelf-filter"
                placeholder="Filter this archive"
                aria-label="Filter this archive"
                value={filter}
                onChange={(e) => setFilter(e.currentTarget.value)}
              />
              {!filter.trim() && (
                <nav className="shelf-crumbs" aria-label="Folder">
                  <button onClick={() => setFolder("")}>Top</button>
                  {crumbs.map((c, i) => (
                    <React.Fragment key={i}>
                      <ChevronRight />
                      <button
                        onClick={() =>
                          setFolder(crumbs.slice(0, i + 1).join("/") + "/")
                        }
                      >
                        {c}
                      </button>
                    </React.Fragment>
                  ))}
                </nav>
              )}
              <div className="shelf-files" data-testid="shelf-files">
                {rows.map((r) => (
                  <button
                    key={r.path}
                    data-testid="shelf-file"
                    data-path={r.path}
                    className={
                      preview?.path === r.path &&
                      preview.archive === current.archive.id
                        ? "active"
                        : ""
                    }
                    onClick={() =>
                      r.directory
                        ? setFolder(r.path)
                        : void show(current.archive.id, r.path)
                    }
                  >
                    {r.directory ? <Folder /> : <File />}
                    <span>{r.name}</span>
                    {r.file && <small>{size(r.file.bytes)}</small>}
                  </button>
                ))}
                {!rows.length && <p className="library-empty">Empty.</p>}
              </div>
              {(preview || note) && (
                <div className="shelf-preview" data-testid="shelf-preview">
                  {preview && preview.archive === current.archive.id && (
                    <>
                      <div className="shelf-head">
                        <div>
                          <h3>{preview.path.split("/").pop()}</h3>
                          <small>
                            {size(preview.bytes)}
                            {preview.truncated && " · showing the start"}
                          </small>
                        </div>
                        <button
                          data-testid="shelf-save"
                          onClick={() =>
                            void save(current.archive.id, preview.path)
                          }
                        >
                          <Download /> Save a copy…
                        </button>
                      </div>
                      {preview.text != null ? (
                        <pre data-testid="shelf-text">{preview.text}</pre>
                      ) : (
                        <p className="library-empty">
                          Not text. Save a copy to open it.
                        </p>
                      )}
                    </>
                  )}
                  {note && (
                    <p className="shelf-note" data-testid="shelf-note">
                      {note}
                    </p>
                  )}
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </section>
  );
}
