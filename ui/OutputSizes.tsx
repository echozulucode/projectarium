import { invoke } from "@tauri-apps/api/core";
import { useLayoutEffect, useRef, useState } from "react";
import { HardDrive } from "lucide-react";
import { size } from "./SpaceReceipt";
import type { Project } from "./main";

type Run = { token?: number };
type Sizes = Map<string, number>;

// A pass belongs to the result scope at invocation. A later pass must never
// receive a delayed answer or cancellation from an earlier one.
export function useOutputSizes(scope: string) {
  const active = useRef<Run>();
  const [progress, setProgress] = useState("");
  const [sizes, setSizes] = useState<Sizes>();
  const [error, setError] = useState(false);
  function cancel() {
    const token = active.current?.token;
    active.current = undefined;
    if (token !== undefined)
      void invoke("cancel_sizes", { run: token }).catch(() => {});
  }
  useLayoutEffect(() => {
    setSizes(undefined);
    setProgress("");
    setError(false);
    return cancel;
  }, [scope]);

  async function measure(rows: Project[]) {
    if (active.current) return;
    const pass: Run = {};
    active.current = pass;
    let done = 0;
    const measured: Sizes = new Map();
    setError(false);
    setProgress("0 / " + rows.length);
    try {
      pass.token = await invoke<number>("begin_sizes");
      for (const row of rows) {
        if (active.current !== pass) return;
        const id = row.candidate.id;
        if (!row.stale) {
          const bytes = await invoke<number>("output_bytes", {
            run: pass.token,
            id,
          }).catch(() => null);
          if (bytes !== null && Number.isSafeInteger(bytes))
            measured.set(id, bytes);
        }
        if (active.current !== pass) return;
        setProgress(++done + " / " + rows.length);
      }
      setSizes(measured);
    } catch {
      if (active.current === pass) setError(true);
    } finally {
      if (active.current === pass) {
        active.current = undefined;
        setProgress("");
      }
    }
  }
  function compare(a: Project, b: Project) {
    return (
      (sizes?.get(b.candidate.id) ?? -1) - (sizes?.get(a.candidate.id) ?? -1)
    );
  }
  function label(id: string) {
    if (!sizes) return null;
    const bytes = sizes.get(id);
    return (
      <span
        className="output-size"
        title="Apparent size in recognized build folders, including protected files. Cleanup eligibility is checked separately."
      >
        Output · {bytes === undefined ? "Unknown" : size(bytes)}
      </span>
    );
  }
  function controls(rows: Project[], locked: boolean) {
    if (progress)
      return (
        <button
          data-testid="cancel-sizes"
          onClick={() => {
            cancel();
            setProgress("");
          }}
        >
          Cancel size check · {progress}
        </button>
      );
    if (!rows.length) return null;
    return (
      <>
        <button
          data-testid="measure-output"
          disabled={locked}
          onClick={() => void measure(rows)}
          title="Check apparent build folder sizes in these results and sort largest first"
        >
          <HardDrive />
          {sizes ? "Recheck sizes" : "Check output sizes"}
        </button>
        {sizes && (
          <button data-testid="clear-sizes" onClick={() => setSizes(undefined)}>
            Largest first ×
          </button>
        )}
        {error && <span role="alert">Size check unavailable. Try again.</span>}
      </>
    );
  }
  return { ranked: !!sizes, compare, controls, label };
}
