import type { UpdateState } from "@/bindings";
import { formatBytes } from "@/lib/format";

export function updateButtonView(state: UpdateState) {
  return {
    hidden: state.kind === "unsupported",
    spinning: state.kind === "checking" || state.kind === "installing",
    dot:
      state.kind === "error"
        ? ("error" as const)
        : "release" in state
          ? ("update" as const)
          : null,
    canCheck:
      state.kind === "idle" ||
      (state.kind === "error" && state.retry.kind === "check"),
    popover: "release" in state || state.kind === "error",
  };
}

export function updateTooltip(
  state: UpdateState,
  version: string,
  confirmed: boolean,
  now: number,
) {
  if (state.kind === "checking") return "Checking for updates…";
  if (state.kind !== "idle") return "Check for updates";
  if (confirmed) return `Reclaim is up to date · ${version}`;
  if (state.checkedAt == null) return "Check for updates · Not checked yet";

  const minutes = Math.max(0, Math.floor((now - state.checkedAt) / 60_000));
  const ago =
    minutes < 1
      ? "just now"
      : minutes < 60
        ? `${minutes} min ago`
        : `${Math.floor(minutes / 60)} hr ago`;
  return `Check for updates · Checked ${ago}`;
}

export function downloadProgress(
  received: number,
  total: number | null | undefined,
) {
  if (!total) {
    return {
      value: null,
      text: formatBytes(received),
      announcement: null,
    };
  }
  const value = Math.min(100, (received / total) * 100);
  return {
    value,
    text: `${formatBytes(received)} of ${formatBytes(total)}`,
    // A screen reader hears each quarter, not every chunk.
    announcement: `Downloaded ${Math.floor(value / 25) * 25}%`,
  };
}
