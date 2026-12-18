import { useLayoutEffect, useRef } from "react";

// Keep a visible project at the same offset when results above it change.
// Prefer the inspected project only if the reader has not scrolled past it.
export function useReadingPosition(
  scope: string,
  selected: string | undefined,
  order: string,
) {
  const lastOrder = useRef<string>();
  const panel = useRef<HTMLElement>(null);
  const anchor = useRef<{ scope: string; id: string; offset: number }>();
  useLayoutEffect(() => {
    const list = panel.current?.querySelector<HTMLElement>(
      ".list, .age-list, .duplicates, .comparison",
    );
    if (!list) return;
    const elements = list.querySelectorAll<HTMLElement>("[data-folder-id]");
    const find = (id: string) =>
      list.querySelector<HTMLElement>(
        '[data-folder-id="' + CSS.escape(id) + '"]',
      );
    const focused = selected ? find(selected) : null;
    const remember = () => {
      const bounds = list.getBoundingClientRect();
      const visible = (r: DOMRect) =>
        r.bottom > bounds.top && r.top < bounds.bottom;
      let item = focused;
      if (!item || !visible(item.getBoundingClientRect())) {
        // Rows and tiles are in vertical order. Avoid walking the entire
        // library on every scroll event near the end of a large result set.
        let low = 0,
          high = elements.length;
        while (low < high) {
          const mid = (low + high) >>> 1;
          if (elements[mid].getBoundingClientRect().bottom <= bounds.top)
            low = mid + 1;
          else high = mid;
        }
        item = elements[low] ?? null;
      }
      if (item)
        anchor.current = {
          scope,
          id: item.dataset.folderId!,
          offset: item.getBoundingClientRect().top - bounds.top,
        };
    };
    const prior = anchor.current;
    if (prior?.scope === scope && lastOrder.current !== order) {
      const row = find(prior.id);
      if (row)
        list.scrollTop +=
          row.getBoundingClientRect().top -
          list.getBoundingClientRect().top -
          prior.offset;
    }
    lastOrder.current = order;
    remember();
    list.addEventListener("scroll", remember, { passive: true });
    return () => list.removeEventListener("scroll", remember);
  }, [scope, selected, order]);
  return panel;
}
