import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { X } from "lucide-react";
import "./removal.css";

type Checkout = { id: string; path: string };
type Scope = {
  id: string;
  source: string;
  keeper: string;
  archive: string;
  destination: string;
};
type Plan = Scope & {
  head: string;
  phrase: string;
  expires: number;
  bytes: number;
};
type Receipt = Scope & {
  state: "quarantined" | "restored" | "pending" | "unavailable";
};
type Props = {
  preferred?: string;
  source?: Checkout;
  keepers: Checkout[];
  close: () => void;
  refresh: () => void;
};

function Locations({ item }: { item: Scope }) {
  return (
    <dl>
      <dt>Original folder</dt>
      <dd>
        <code>
          <bdi>{item.source}</bdi>
        </code>
      </dd>
      <dt>Keep in place</dt>
      <dd>
        <code>
          <bdi>{item.keeper}</bdi>
        </code>
      </dd>
      <dt>Verified ZIP</dt>
      <dd>
        <code>
          <bdi>{item.archive}</bdi>
        </code>
      </dd>
      <dt>Quarantine</dt>
      <dd>
        <code>
          <bdi>{item.destination}</bdi>
        </code>
      </dd>
      <dt>Operation</dt>
      <dd>
        <code>{item.id}</code>
      </dd>
    </dl>
  );
}
function Result({ item }: { item: Receipt }) {
  return (
    <>
      <strong className="removal-state">{item.state}</strong>
      {item.state === "quarantined" ? (
        <p>
          The checkout remains on disk. Use checkout history to review recovery.
        </p>
      ) : item.state === "restored" ? (
        <p>The checkout returned to its original location.</p>
      ) : (
        <p className="blocked">
          Location or integrity is uncertain. Check the original folder and
          quarantine before taking further action. Keep the verified ZIP.
        </p>
      )}
      <Locations item={item} />
    </>
  );
}

export function Removal({ source, keepers, close, refresh, preferred }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [keeper, setKeeper] = useState(preferred ?? "");
  const [plan, setPlan] = useState<Plan>();
  const [confirmation, setConfirmation] = useState("");
  const [expired, setExpired] = useState(false);
  const [history, setHistory] = useState<Receipt[]>([]);
  const [recover, setRecover] = useState<Receipt>();
  const [receipt, setReceipt] = useState<Receipt>();
  const [stage, setStage] = useState(source ? "" : "Reading checkout history…");
  const [error, setError] = useState("");
  const [openError, setOpenError] = useState("");
  const selected = keepers.find((k) => k.id === keeper && k.id !== source?.id);

  useEffect(() => {
    dialog.current?.showModal();
    if (source) return;
    let live = true;
    invoke<Receipt[]>("removals")
      .then((items) => {
        if (live) setHistory(items);
      })
      .catch((e) => {
        if (live) setError(String(e));
      })
      .finally(() => {
        if (live) setStage("");
      });
    return () => {
      live = false;
    };
  }, [source?.id]);
  useEffect(() => {
    if (!plan) return;
    const timer = setTimeout(
      () => setExpired(true),
      Math.max(0, plan.expires * 1000 - Date.now()),
    );
    return () => clearTimeout(timer);
  }, [plan]);
  useEffect(() => {
    dialog.current?.scrollTo(0, 0);
  }, [stage, recover]);

  async function review() {
    if (stage || !source || !selected) return;
    setError("");
    setStage("Checking both checkouts and the full archive…");
    try {
      const result = await invoke<Plan>("removal_review", {
        id: source.id,
        keeper: selected.id,
      });
      if (result.source !== source.path || result.keeper !== selected.path)
        throw new Error(
          "Checkout paths changed. Close and refresh the catalog.",
        );
      setPlan(result);
    } catch (e) {
      setError(String(e));
    } finally {
      setStage("");
    }
  }

  const ready =
    !!plan &&
    !!plan.phrase &&
    confirmation === plan.phrase &&
    !expired &&
    !stage &&
    !error;
  async function submit() {
    if (stage || error || receipt) return;
    let request: Promise<Receipt>;
    if (recover?.state === "quarantined") {
      setStage("Checking the original location and recovering the checkout…");
      request = invoke("recover_checkout", { id: recover.id });
    } else if (ready && plan && Date.now() < plan.expires * 1000) {
      setStage("Revalidating the checkout before moving it…");
      request = invoke("removal_apply", { id: plan.id, confirmation });
    } else return;
    try {
      setReceipt(await request);
    } catch (e) {
      setError(String(e) + " Check checkout history before retrying.");
    } finally {
      setStage("");
      refresh();
    }
  }

  return (
    <dialog
      ref={dialog}
      className="report removal"
      aria-labelledby="removal-title"
      onClose={close}
      onCancel={(e) => {
        if (stage) e.preventDefault();
      }}
    >
      <div className="bar">
        <h2 id="removal-title">
          {receipt
            ? "Checkout receipt"
            : recover
              ? "Recover checkout"
              : source
                ? "Quarantine a checkout"
                : "Checkout history"}
        </h2>
        <button disabled={!!stage} onClick={close} data-testid="removal-close">
          <X />
          Close
        </button>
      </div>
      {error && <p role="alert">{error}</p>}
      {source && error && !plan && !stage && (
        <div>
          <button
            data-testid="inspect-original"
            onClick={() => {
              setOpenError("");
              invoke("open_folder", { id: source.id }).catch((e) =>
                setOpenError(String(e)),
              );
            }}
          >
            Open original folder
          </button>
          {openError && <p role="alert">{openError}</p>}
        </div>
      )}
      {stage ? (
        <div className="job" role="status">
          <progress />
          {stage}
        </div>
      ) : receipt ? (
        <section className="inspection" data-testid="removal-receipt">
          <Result item={receipt} />
        </section>
      ) : recover ? (
        <>
          <p>
            Move the entire checkout back from quarantine to the exact original
            folder? The destination must be vacant. The surviving checkout and
            ZIP stay in place.
          </p>
          <Locations item={recover} />
          <div className="bar">
            <button
              onClick={() => {
                setError("");
                setRecover(undefined);
              }}
            >
              Back
            </button>
            <button
              className="primary"
              data-testid="recover-confirm"
              disabled={!!error}
              onClick={submit}
            >
              Recover to original folder
            </button>
          </div>
        </>
      ) : plan ? (
        <>
          <p className="blocked">
            The entire original folder, including Git metadata and local files,
            will move into quarantine. Nothing is permanently deleted and no
            disk space is freed. The surviving checkout and a test extraction of
            the ZIP were verified locally. No remote backup was checked.
          </p>
          <Locations item={plan} />
          <dl>
            <dt>HEAD</dt>
            <dd>
              <code>{plan.head}</code>
            </dd>
            <dt>Apparent size</dt>
            <dd>{plan.bytes.toLocaleString()} bytes</dd>
            <dt>Expires</dt>
            <dd>{new Date(plan.expires * 1000).toLocaleString()}</dd>
          </dl>
          {expired && (
            <p role="alert">Review expired. Close and start a new review.</p>
          )}
          <label>
            Type <strong data-testid="removal-phrase">{plan.phrase}</strong> to
            confirm this move.
            <input
              type="text"
              autoComplete="off"
              spellCheck={false}
              data-testid="removal-confirm"
              disabled={expired || !!error}
              value={confirmation}
              onChange={(e) => setConfirmation(e.target.value)}
            />
          </label>
          <button
            data-testid="removal-apply"
            className="move-checkout"
            disabled={!ready}
            onClick={submit}
          >
            Move entire checkout to quarantine
          </button>
        </>
      ) : source ? (
        <>
          {!error && (
            <p>
              Moving a checkout requires a verified full ZIP with all files.
              Checking the two copies leaves both in place.
            </p>
          )}
          <dl>
            <dt>Move from</dt>
            <dd>
              <code>
                <bdi>{source.path}</bdi>
              </code>
            </dd>
          </dl>
          <label>
            {preferred ? "Designated keeper" : "Checkout to keep"}
            <select
              data-testid="removal-keeper"
              value={keeper}
              onChange={(e) => {
                setError("");
                setOpenError("");
                setKeeper(e.target.value);
              }}
            >
              <option value="">Choose a different checkout…</option>
              {keepers
                .filter((k) => k.id !== source.id)
                .map((k) => (
                  <option key={k.id} value={k.id}>
                    {k.path}
                  </option>
                ))}
            </select>
          </label>
          <p>
            A shared origin alone cannot prove the copies match. Review checks
            both checkouts and the ZIP before you can confirm a move.
          </p>
          <button
            className="primary"
            data-testid="removal-review"
            disabled={!selected}
            onClick={review}
          >
            Review quarantine
          </button>
        </>
      ) : (
        <>
          {!error && !history.length && <p>No checkout moves recorded.</p>}
          {history.map((item) => (
            <section className="inspection" key={item.id}>
              <Result item={item} />
              {item.state === "quarantined" && (
                <button
                  data-testid="recover-review"
                  onClick={() => setRecover(item)}
                >
                  Review recovery
                </button>
              )}
            </section>
          ))}
        </>
      )}
    </dialog>
  );
}
