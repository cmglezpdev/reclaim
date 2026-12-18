import { readFileSync } from "node:fs";

const [version, url, sigFile, notesFile] = process.argv.slice(2);

if (!version || !url || !sigFile || !notesFile) {
  throw new Error(
    "Usage: node scripts/updater-manifest.mjs <version> <url> <sig-file> <notes-file>",
  );
}

const signature = readFileSync(sigFile, "utf8").trim();
if (!signature) throw new Error(`${sigFile} is empty`);

// One universal app runs on both, so both platforms point at it.
const update = { signature, url };

const manifest = {
  version,
  notes: readFileSync(notesFile, "utf8").trim(),
  pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
  platforms: {
    "darwin-aarch64": update,
    "darwin-x86_64": update,
  },
};

process.stdout.write(`${JSON.stringify(manifest, null, 2)}\n`);
