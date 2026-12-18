import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, normalize } from "node:path";

const SECTIONS = ["Why", "Decision", "Rejected", "Limits"];
const REQUIRED = ["Why", "Decision"];
const MAX_LINES = 50;

const tracked = execFileSync("git", ["ls-files", "-co", "--exclude-standard"], {
  encoding: "utf8",
})
  .split("\n")
  .filter((file) => file && existsSync(file));
const adrs = new Map(
  tracked
    .map((file) => [
      file.match(/^docs\/adr\/(\d{4})-[a-z0-9-]+\.md$/)?.[1],
      file,
    ])
    .filter(([number]) => number),
);
const problems = [];

for (const file of tracked.filter(
  (file) => file.endsWith(".md") && file !== "CHANGELOG.md",
)) {
  const text = readFileSync(file, "utf8");
  for (const [, target] of text.matchAll(/\]\(([^)\s]+)\)/g)) {
    if (/^(https?:|mailto:|#)/.test(target)) continue;
    const path = normalize(join(dirname(file), target.split("#")[0]));
    if (!existsSync(path))
      problems.push(`${file}: link to ${target} leads nowhere`);
  }
}

const mentions = /\bADRs? (\d{4})\b|\badr\/(\d{4})\b/g;
for (const file of tracked.filter((file) =>
  /\.(md|rs|ts|tsx|mjs|toml|yml|sh|json)$/.test(file),
)) {
  if (file === "CHANGELOG.md" || file === "scripts/check-docs.mjs") continue;
  for (const match of readFileSync(file, "utf8").matchAll(mentions)) {
    const number = match[1] ?? match[2];
    if (!adrs.has(number))
      problems.push(`${file}: names ADR ${number}, which does not exist`);
  }
}

for (const [number, file] of adrs) {
  const lines = readFileSync(file, "utf8").trimEnd().split("\n");
  if (!lines[0].startsWith(`# ${number}. `))
    problems.push(`${file}: first line must be "# ${number}. The decision"`);
  const sections = lines
    .filter((line) => line.startsWith("## "))
    .map((line) => line.slice(3));
  const expected = SECTIONS.filter((section) => sections.includes(section));
  if (
    sections.join() !== expected.join() ||
    REQUIRED.some((section) => !sections.includes(section))
  ) {
    problems.push(
      `${file}: sections must be ${SECTIONS.join(", ")} in that order, with ${REQUIRED.join(" and ")}`,
    );
  }
  if (lines.length > MAX_LINES) {
    problems.push(
      `${file}: ${lines.length} lines, over ${MAX_LINES}. Keep the reasons and cut what the code shows`,
    );
  }
}

if (problems.length > 0) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`docs ok: ${adrs.size} ADRs`);
