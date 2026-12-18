// The app shows each `### Title` and its `* item` lines, so links, commit
// hashes and scopes are dropped here.
import { readFileSync } from "node:fs";

const [version, path = "CHANGELOG.md"] = process.argv.slice(2);

if (!version) {
  throw new Error(
    "Usage: node scripts/release-notes.mjs <version> [CHANGELOG.md]",
  );
}

const lines = readFileSync(path, "utf8").split("\n");
const heading = (line) => line.startsWith("## ");

// release-please writes `## 0.1.0 (date)` for the first release and
// `## [0.2.0](compare link) (date)` after it.
const start = lines.findIndex(
  (line) =>
    heading(line) &&
    (line.startsWith(`## [${version}]`) || line.startsWith(`## ${version} `)),
);

if (start === -1) throw new Error(`${path} has no section for ${version}`);

const end = lines.findIndex((line, index) => index > start && heading(line));

const notes = lines
  .slice(start + 1, end === -1 ? undefined : end)
  .map((line) =>
    line
      .replace(/\s*\(\[[^\]]*\]\([^)]*\)\)/g, "")
      .replace(/,\s*closes\b.*$/i, "")
      .replace(/^\* \*\*[^*]+:\*\* /, "* ")
      .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
      .trimEnd(),
  )
  .join("\n")
  .replace(/\n{3,}/g, "\n\n")
  .trim();

process.stdout.write(`${notes}\n`);
