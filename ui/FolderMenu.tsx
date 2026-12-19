import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { Copy, FolderOpen, Sparkles, Trash2 } from "lucide-react";
import type { Project } from "./main";
import "./FolderMenu.css";

type Props = {
  rows: Project[];
  roots: { root: { id: string; path: string }; last: { outcome: string } }[];
  /** Opens the Clean or Deep clean review for a project. */
  onClean?: (id: string, mode: "artifacts" | "squeaky") => void;
  /** Why a project can't be cleaned right now, or nothing when it can. */
  cleanBlocked?: (id: string) => string | undefined;
};
type Target = {
  id: string;
  location: boolean;
  anchor: HTMLElement;
  x: number;
  y: number;
};

const selector =
  "[data-checkout],[data-include],[data-location],[data-folder-id]";

export function FolderMenu({ rows, roots, onClean, cleanBlocked }: Props) {
  const [target, setTarget] = useState<Target>();
  const [error, setError] = useState("");
  const menu = useRef<HTMLDivElement>(null);
  const root = target?.location
    ? roots.find((r) => r.root.id === target.id)
    : undefined;
  const project =
    target && !target.location
      ? rows.find((r) => r.candidate.id === target.id)
      : undefined;
  const path = root?.root.path ?? project?.candidate.path;
  const unavailable =
    (!!root && root.last.outcome !== "complete") || !!project?.stale;

  useEffect(() => {
    function show(event: MouseEvent | KeyboardEvent) {
      if (!(event.target instanceof Element)) return;
      const anchor = event.target.closest<HTMLElement>(selector);
      if (!anchor || anchor.closest("dialog")) return;
      const data = anchor.dataset;
      const id =
        data.location ?? data.folderId ?? data.checkout ?? data.include;
      if (!id) return;
      event.preventDefault();
      const rect = anchor.getBoundingClientRect();
      const pointer =
        event instanceof MouseEvent && (event.clientX || event.clientY);
      setError("");
      setTarget({
        anchor,
        id,
        location: data.location !== undefined,
        x: pointer ? event.clientX : rect.left + 8,
        y: pointer ? event.clientY : rect.bottom,
      });
    }
    function key(event: KeyboardEvent) {
      if (
        event.key === "ContextMenu" ||
        (event.shiftKey && event.key === "F10")
      )
        show(event);
    }
    document.addEventListener("contextmenu", show);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("contextmenu", show);
      document.removeEventListener("keydown", key);
    };
  }, []);

  useLayoutEffect(() => {
    const node = menu.current;
    if (!target) return;
    if (!node || !path || !target.anchor.isConnected) {
      setTarget(undefined);
      return;
    }
    node.style.left =
      Math.max(
        6,
        Math.min(target.x, window.innerWidth - node.offsetWidth - 6),
      ) + "px";
    node.style.top =
      Math.max(
        6,
        Math.min(target.y, window.innerHeight - node.offsetHeight - 6),
      ) + "px";
    node
      .querySelector<HTMLButtonElement>("button")
      ?.focus({ preventScroll: true });
  }, [target, path, error]);

  useEffect(() => {
    if (!target) return;
    function dismiss() {
      setTarget(undefined);
    }
    function outside(e: Event) {
      if (!(e.target instanceof Node && menu.current?.contains(e.target)))
        dismiss();
    }
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("focusin", outside, true);
    document.addEventListener("scroll", outside, true);
    window.addEventListener("resize", dismiss);
    window.addEventListener("blur", dismiss);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("focusin", outside, true);
      document.removeEventListener("scroll", outside, true);
      window.removeEventListener("resize", dismiss);
      window.removeEventListener("blur", dismiss);
    };
  }, [target]);

  if (!target || !path) return null;
  function close() {
    setTarget(undefined);
    target?.anchor.focus({ preventScroll: true });
  }
  return createPortal(
    <div
      ref={menu}
      className="folder-menu"
      role="menu"
      aria-label="Folder actions"
      data-testid="folder-menu"
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        if (e.key === "Escape" || e.key === "Tab") {
          if (e.key === "Escape") e.preventDefault();
          close();
          return;
        }
        if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
        e.preventDefault();
        const items = Array.from(
          e.currentTarget.querySelectorAll<HTMLButtonElement>("button:enabled"),
        );
        const index = items.findIndex(
          (item) => item === document.activeElement,
        );
        const next =
          e.key === "Home"
            ? 0
            : e.key === "End"
              ? items.length - 1
              : (index + (e.key === "ArrowDown" ? 1 : -1) + items.length) %
                items.length;
        items[next]?.focus();
      }}
    >
      <div className="folder-menu-path" title={path}>
        <bdi>{path}</bdi>
      </div>
      <button
        role="menuitem"
        tabIndex={-1}
        data-testid="copy-folder-path"
        onClick={async () => {
          try {
            await navigator.clipboard.writeText(path);
            close();
          } catch {
            setError("Could not copy the folder path.");
          }
        }}
      >
        <Copy aria-hidden /> Copy folder path
      </button>
      <button
        role="menuitem"
        tabIndex={-1}
        data-testid="open-in-explorer"
        disabled={unavailable}
        title={
          unavailable ? "Refresh this location before opening it." : undefined
        }
        onClick={() =>
          invoke("open_folder", { id: target.id, location: target.location })
            .then(close)
            .catch((e) => setError(String(e)))
        }
      >
        <FolderOpen aria-hidden /> Open in Explorer
      </button>
      {project && onClean && (
        <>
          <div className="folder-menu-separator" role="separator" />
          {(
            [
              ["artifacts", "clean-folder", "Clean…", Sparkles],
              ["squeaky", "deep-clean-folder", "Deep clean…", Trash2],
            ] as const
          ).map(([mode, test, label, Icon]) => {
            const blocked = cleanBlocked?.(project.candidate.id);
            return (
              <button
                key={mode}
                role="menuitem"
                tabIndex={-1}
                data-testid={test}
                disabled={!!blocked}
                title={blocked}
                onClick={() => {
                  setTarget(undefined);
                  onClean(project.candidate.id, mode);
                }}
              >
                <Icon aria-hidden /> {label}
              </button>
            );
          })}
        </>
      )}
      {error && <div role="alert">{error}</div>}
    </div>,
    document.body,
  );
}
