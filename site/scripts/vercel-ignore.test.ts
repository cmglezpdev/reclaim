import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { afterEach, beforeEach, test } from "node:test";

const SKIP = 0;
const BUILD = 1;
const script = resolve(import.meta.dirname, "vercel-ignore.sh");
let root: string;
let source: string;

// The script fetches from GitHub. This sends that URL to the local repository.
const env = () => ({
  PATH: process.env.PATH,
  GIT_CONFIG_GLOBAL: "/dev/null",
  GIT_CONFIG_COUNT: "1",
  GIT_CONFIG_KEY_0: `url.file://${source}.insteadOf`,
  GIT_CONFIG_VALUE_0: "https://github.com/cmglezpdev/reclaim.git",
});

const git = (cwd: string, ...args: string[]) =>
  execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], {
    cwd,
    env: env(),
    encoding: "utf8",
  }).trim();

let edits = 0;

function commit(file: string): string {
  writeFileSync(join(source, file), String(edits++));
  git(source, "add", ".");
  git(source, "commit", "-qm", file);
  return git(source, "rev-parse", "HEAD");
}

/** Runs the script the way Vercel does: in site/ of a clone with 10 commits and no remote. */
function ignore(
  branch: string,
  vercel: { VERCEL_ENV: string; VERCEL_GIT_PREVIOUS_SHA?: string },
) {
  const clone = join(root, `clone-${edits++}`);
  git(
    root,
    "clone",
    "-q",
    "--depth=10",
    "--branch",
    branch,
    `file://${source}`,
    clone,
  );
  git(clone, "remote", "remove", "origin");
  return spawnSync("sh", [script], {
    cwd: join(clone, "site"),
    env: { ...env(), ...vercel },
  }).status;
}

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "vercel-ignore-"));
  source = join(root, "source");
  mkdirSync(join(source, "site"), { recursive: true });
  git(source, "init", "-qb", "main");
  git(source, "config", "uploadpack.allowAnySHA1InWant", "true");
  commit("site/page");
});

afterEach(() => rmSync(root, { recursive: true, force: true }));

test("production skips a merge that only changes the app", () => {
  const deployed = commit("site/page");
  commit("app");
  assert.equal(
    ignore("main", {
      VERCEL_ENV: "production",
      VERCEL_GIT_PREVIOUS_SHA: deployed,
    }),
    SKIP,
  );
});

test("production still skips when the last deployment is older than the clone", () => {
  const deployed = commit("site/page");
  for (let i = 0; i < 12; i++) commit("app");
  assert.equal(
    ignore("main", {
      VERCEL_ENV: "production",
      VERCEL_GIT_PREVIOUS_SHA: deployed,
    }),
    SKIP,
  );
});

test("production builds a change to site/, and its first deployment", () => {
  const deployed = commit("site/page");
  commit("site/page");
  commit("app");
  assert.equal(
    ignore("main", {
      VERCEL_ENV: "production",
      VERCEL_GIT_PREVIOUS_SHA: deployed,
    }),
    BUILD,
  );
  assert.equal(ignore("main", { VERCEL_ENV: "production" }), BUILD);
});

test("a branch that leaves site/ alone gets no preview, even when main changed site/ since", () => {
  git(source, "checkout", "-qb", "change");
  for (let i = 0; i < 12; i++) commit("app");
  git(source, "checkout", "-q", "main");
  commit("site/page");
  assert.equal(ignore("change", { VERCEL_ENV: "preview" }), SKIP);
});

test("a branch that changes site/ gets a preview", () => {
  git(source, "checkout", "-qb", "change");
  commit("site/page");
  commit("app");
  assert.equal(ignore("change", { VERCEL_ENV: "preview" }), BUILD);
});
