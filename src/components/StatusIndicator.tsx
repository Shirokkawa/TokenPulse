import type { ApiStatus } from "../types";

const STATUS_META: Record<
  ApiStatus,
  { label: string; className: string }
> = {
  "no-key": { label: "No API Key", className: "st-neutral" },
  connecting: { label: "Connecting…", className: "st-connecting" },
  connected: { label: "Connected", className: "st-ok" },
  offline: { label: "Offline", className: "st-warn" },
  error: { label: "Error", className: "st-err" },
};

export function StatusIndicator({ status }: { status: ApiStatus }) {
  const meta = STATUS_META[status] ?? STATUS_META.error;
  return (
    <span className={`status ${meta.className}`} title={meta.label}>
      <span className="dot" />
      {meta.label}
    </span>
  );
}
