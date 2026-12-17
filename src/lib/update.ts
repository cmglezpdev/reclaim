import type { UpdateState } from "@/bindings";
import { formatBytes } from "@/lib/format";

/** What the update button looks like and does in each state. */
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
    // Rust ignores a check while a release is known, so it is not lost.
    canCheck:
      state.kind === "idle" ||
      (state.kind === "error" && state.retry.kind === "check"),
    popover: "release" in state || state.kind === "error",
  };
}

/**
 * The tooltip of the button when there is no popover. `confirmed` is true
 * right after a check the user asked for found nothing.
 */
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

/** The bar and label of a download, or no bar when its size is unknown. */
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
