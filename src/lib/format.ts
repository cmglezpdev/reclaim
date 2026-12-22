import type { Fact } from "@/bindings";

const units = ["B", "KB", "MB", "GB", "TB"];

function rounded(value: number, unit: number) {
  const oneDecimal = value.toFixed(1);
  return unit === 0 || Number(oneDecimal) >= 100
    ? value.toFixed(0)
    : oneDecimal;
}

/** Decimal units (1 GB = 10^9 bytes), as Finder does. */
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

const ages = {
  long: new Intl.RelativeTimeFormat("en-US", { numeric: "auto" }),
  narrow: new Intl.RelativeTimeFormat("en-US", {
    numeric: "auto",
    style: "narrow",
  }),
};

export function formatAge(
  seconds: number,
  now = Date.now(),
  style: keyof typeof ages = "long",
) {
  const relative = ages[style];
  const elapsed = Math.max(0, now / 1000 - seconds);
  if (elapsed < 60) return "just now";
  if (elapsed < 3_600)
    return relative.format(-Math.floor(elapsed / 60), "minute");
  if (elapsed < 86_400)
    return relative.format(-Math.floor(elapsed / 3_600), "hour");
  const days = Math.floor(elapsed / 86_400);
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
