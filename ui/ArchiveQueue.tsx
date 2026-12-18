import React, { useEffect, useRef, useState, type ComponentType } from "react";
import "./queue.css";

type Item = { id: string; path: string };
type Props = {
  items: Item[];
  close: () => void;
  Dialog: ComponentType<{
    id?: string;
    close: () => void;
    onCreated?: (id: string) => void;
    queue?: { position: number; total: number; end: () => void };
  }>;
};

export function ArchiveQueue({ items, close, Dialog }: Props) {
  // Snapshot the selection once. A refresh or a filter change must never add
  // another project to a running review.
  const [queue] = useState(() =>
    Array.from(new Map(items.map((item) => [item.id, { ...item }])).values()),
  );
  const [index, setIndex] = useState(0);
  const [ended, setEnded] = useState(false);
  const [receipts, setReceipts] = useState(() => new Map<string, string>());
  const summary = useRef<HTMLDialogElement>(null);
  const current = queue[index];
  const finished = ended || !current;

  useEffect(() => {
    if (finished) summary.current?.showModal();
  }, [finished]);

  if (!finished) {
    // Remount for each review, including after a skip. No retained omissions,
    // receipt state or approval can carry over to another checkout.
    return (
      <Dialog
        key={current.id}
        id={current.id}
        queue={{
          position: index + 1,
          total: queue.length,
          end: () => setEnded(true),
        }}
        onCreated={(receipt) =>
          setReceipts((old) => new Map(old).set(current.id, receipt))
        }
        close={() => setIndex(index + 1)}
      />
    );
  }

  return (
    <dialog
      className="report queue-summary"
      ref={summary}
      onClose={close}
      data-testid="queue-summary"
    >
      <div className="bar">
        <h2>{ended ? "Archive queue stopped" : "Archive queue complete"}</h2>
        <button data-testid="queue-done" onClick={close}>
          Done
        </button>
      </div>
      <p role="status">
        {receipts.size} of {queue.length} archived. Original projects stay in
        place.
      </p>
      <ol>
        {queue.map((item, i) => {
          const receipt = receipts.get(item.id);
          return (
            <li key={item.id} data-testid="queue-result">
              <div>
                <code>
                  <bdi>{item.path}</bdi>
                </code>
                {receipt && <small>Receipt · {receipt}</small>}
              </div>
              <span>
                {receipt
                  ? "Archived"
                  : i > index
                    ? "Not reviewed"
                    : "No receipt"}
              </span>
            </li>
          );
        })}
      </ol>
    </dialog>
  );
}
