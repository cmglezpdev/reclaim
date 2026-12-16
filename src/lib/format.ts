import type { Fact } from "@/bindings";

const units = ["B", "KB", "MB", "GB", "TB"];

/** Formats a size with decimal units (1 GB = 10^9 bytes), as Finder does. */
export function formatBytes(bytes: number) {
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  return `${value.toFixed(digits)} ${units[unit]}`;
}

export function formatCount(count: number) {
  return count.toLocaleString("en-US");
}

export function formatFact(fact: Fact) {
  return fact.value.text ?? formatBytes(fact.value.bytes ?? 0);
}
