import React, { useRef, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Star } from "lucide-react";
import type { Project } from "./main";

export type KeeperChoice = {
  id: string;
  path: string;
  peer?: string;
  expected?: string;
  previous?: string;
  clear: boolean;
};

export function KeeperDialog({
  choice,
  close,
  changed,
}: {
  choice: KeeperChoice;
  close: () => void;
  changed: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  const label = choice.clear
    ? "Clear keeper"
    : choice.expected
      ? "Change keeper"
      : "Set keeper";
  async function save() {
    if (saving || error) return;
    setSaving(true);
    try {
      if (choice.clear) await invoke("clear_keeper", { id: choice.id });
      else
        await invoke("set_keeper", {
          id: choice.id,
          peer: choice.peer,
          expected: choice.expected ?? null,
        });
      changed();
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  }
  return (
    <dialog
      ref={dialog}
      className="keeper-dialog"
      aria-labelledby="keeper-title"
      onClose={close}
      onCancel={(e) => {
        if (saving) e.preventDefault();
      }}
    >
      <h2 id="keeper-title">{label}</h2>
      {choice.expected && !choice.clear && (
        <>
          <p>Previous keeper</p>
          <code>
            {choice.previous || "Outside the current results or unavailable"}
          </code>
        </>
      )}
      <p>
        {choice.clear
          ? "Stop protecting this checkout from removal?"
          : "Keep this checkout for this origin?"}
      </p>
      <code>
        <bdi>{choice.path}</bdi>
      </code>
      <p>
        {choice.clear
          ? "Clearing this preference moves nothing. Any future removal requires a separate review."
          : "The keeper stays out of bulk selections and cannot be retired. This preference is saved in the catalog. It does not verify a backup or change any project files."}
      </p>
      {error && <p role="alert">{error}</p>}
      <div className="keeper-actions">
        <button disabled={saving} onClick={close}>
          Cancel
        </button>
        <button
          className="primary"
          data-testid="keeper-confirm"
          disabled={saving || !!error}
          onClick={save}
        >
          {saving ? "Saving…" : label}
        </button>
      </div>
    </dialog>
  );
}

export function KeeperButton({
  row,
  active,
  disabled,
  onChoose,
}: {
  row: Project;
  active: boolean;
  disabled: boolean;
  onChoose: (row: Project) => void;
}) {
  return (
    <button
      className="keeper-button"
      disabled={disabled}
      data-testid="keeper-toggle"
      aria-pressed={active}
      title={
        active ? "Review or clear keeper" : "Keep this checkout for this origin"
      }
      aria-label={
        (active ? "Clear keeper " : "Set keeper ") + row.candidate.path
      }
      onClick={() => onChoose(row)}
    >
      <Star fill={active ? "currentColor" : "none"} />
      {active ? "Keeper" : "Keep"}
    </button>
  );
}
