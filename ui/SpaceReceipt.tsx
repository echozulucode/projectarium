import "./space.css";

export type SpaceSample = { drive: string; free: number };

type Props = {
  kind: "archive" | "cleanup" | "delete";
  bytes: number;
  before: SpaceSample | null;
  after: SpaceSample | null;
};

export function size(bytes: number, signed = false) {
  const units = ["bytes", "KiB", "MiB", "GiB", "TiB", "PiB"];
  let unit = 0;
  while (Math.abs(bytes) >= 1024 && unit < units.length - 1) {
    bytes /= 1024;
    ++unit;
  }
  return (
    bytes.toLocaleString(undefined, {
      signDisplay: signed ? "exceptZero" : "auto",
      maximumFractionDigits: 2,
    }) +
    " " +
    units[unit]
  );
}

function reading(sample: SpaceSample | null) {
  return sample ? `${sample.drive} ${size(sample.free)}` : "Unavailable";
}

export function SpaceReceipt({ kind, bytes, before, after }: Props) {
  const delta =
    before && after && before.drive === after.drive
      ? after.free - before.free
      : null;
  return (
    <div className="space-receipt" data-testid="space-receipt">
      <strong>
        {bytes.toLocaleString()}{" "}
        {kind === "archive"
          ? "ZIP bytes added"
          : kind === "delete"
            ? "bytes deleted"
            : "bytes moved to quarantine"}
      </strong>
      {kind !== "delete" && (
        <div>
          {kind === "archive"
            ? "The source stays in place."
            : "Quarantine retains the files."}{" "}
          No space reclaimed.
        </div>
      )}
      <div className="space-readings">
        <div>
          Free before
          <strong title={before?.free.toLocaleString()}>
            {reading(before)}
          </strong>
        </div>
        <div>
          Free after
          <strong title={after?.free.toLocaleString()}>{reading(after)}</strong>
        </div>
        <div>
          Change in free space
          <strong>{delta === null ? "Unavailable" : size(delta, true)}</strong>
        </div>
      </div>
      Windows reports available space on the catalog drive. Other writes can
      affect these readings.
    </div>
  );
}
