import type { Fact } from "@/bindings";

const units = ["B", "KB", "MB", "GB", "TB"];

/** Bytes as whole numbers; other units with one decimal below 100. */
function rounded(value: number, unit: number) {
  const oneDecimal = value.toFixed(1);
  return unit === 0 || Number(oneDecimal) >= 100
    ? value.toFixed(0)
    : oneDecimal;
}

/** Formats a size with decimal units (1 GB = 10^9 bytes), as Finder does. */
export function formatBytes(bytes: number) {
  let value = bytes;
  let unit = 0;
  let text = rounded(value, unit);
  // Pick the unit after rounding, so 999,600 bytes reads "1.0 MB" and not "1000 KB".
  while (Number(text) >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
    text = rounded(value, unit);
  }
  return `${text} ${units[unit]}`;
}

export function formatCount(count: number) {
  return count.toLocaleString("en-US");
}

export function formatFact(fact: Fact) {
  return fact.value.text ?? formatBytes(fact.value.bytes ?? 0);
}

const relative = new Intl.RelativeTimeFormat("en-US", { numeric: "auto" });

/** How long ago a moment was, such as "3 months ago". */
export function formatAge(seconds: number, now = Date.now()) {
  const days = Math.max(0, Math.floor((now / 1000 - seconds) / 86_400));
  const months = Math.round(days / 30);
  if (days < 30) return relative.format(-days, "day");
  if (months < 12) return relative.format(-months, "month");
  return relative.format(-Math.max(1, Math.round(days / 365)), "year");
}

export function formatDate(seconds: number) {
  return new Date(seconds * 1000).toLocaleDateString("en-US", {
    dateStyle: "medium",
  });
}
