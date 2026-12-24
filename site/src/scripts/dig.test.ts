import assert from "node:assert/strict";
import { test } from "node:test";
import {
  FINDS,
  inLayer,
  LAYERS,
  READY,
  ROWS,
  total,
  type FindId,
} from "../data/finds.ts";
import {
  digUp,
  freed,
  plan,
  rowLeft,
  toggleFind,
  togglePick,
  totals,
  untouched,
} from "./dig.ts";

const row = (name: string) => {
  const found = ROWS.find((row) => row.name === name);
  assert.ok(found, name);
  return found;
};
const planned = (dig: typeof untouched) => plan(dig).map((find) => find.id);
const everything = digUp(
  untouched,
  READY.map((find) => find.id),
);

test("the sample adds up to 100 GB, by status and by layer", () => {
  assert.equal(total(FINDS), 100);
  assert.deepEqual(totals(untouched), {
    dug: 0,
    ready: 80,
    look: 13.7,
    stays: 6.3,
  });
  assert.deepEqual(
    LAYERS.map((layer) => [layer, total(inLayer(layer))]),
    [
      ["Caches", 26.2],
      ["Projects", 40.6],
      ["Worktrees", 21.5],
      ["Docker", 11.7],
    ],
  );
});

test("the core lists the five biggest kinds and folds the rest", () => {
  assert.deepEqual(
    ROWS.map((row) => [row.name, total(row.finds)]),
    [
      ["Rust target", 14.2],
      ["Merged worktrees", 12.8],
      ["pnpm store", 8.4],
      ["Worktree builds", 8.3],
      ["node_modules", 5.7],
      ["10 smaller kinds", 30.6],
    ],
  );
});

test("digging moves a find from ready to dug, and digging it twice counts once", () => {
  const dig = digUp(digUp(untouched, ["rust-target"]), ["rust-target"]);
  assert.deepEqual(totals(dig), {
    dug: 14.2,
    ready: 65.8,
    look: 13.7,
    stays: 6.3,
  });
  assert.equal(rowLeft(dig, row("Rust target")).gb, 0);
  assert.deepEqual(totals(toggleFind(dig, "rust-target")), totals(untouched));
});

test("every order of digging keeps the total at 100 GB", () => {
  let dig = untouched;
  for (const find of READY.toReversed()) {
    dig = toggleFind(dig, find.id);
    assert.equal(total(Object.values(totals(dig)).map((gb) => ({ gb }))), 100);
  }
  assert.equal(totals(dig).ready, 0);
});

test("one root out of the ground leaves the other in the row and in the plan", () => {
  const dig = digUp(untouched, ["tax-rules"]);
  const merged = row("Merged worktrees");
  assert.deepEqual(rowLeft(dig, merged), { gb: 5.4, parts: 1 });
  assert.deepEqual(planned(togglePick(dig, merged.id)), ["login-form"]);
});

test("the plan holds the picked rows, or everything left when none is picked", () => {
  const dig = digUp(untouched, ["pnpm"]);
  assert.equal(total(plan(dig)), 71.6);
  assert.ok(!planned(dig).includes("pnpm"));
  const picked = togglePick(dig, row("Rust target").id);
  assert.deepEqual(planned(picked), ["rust-target"]);
  assert.equal(total(plan(togglePick(picked, row("Rust target").id))), 71.6);
});

test("a row with nothing left loses its pick and cannot be picked", () => {
  const rust = row("Rust target").id;
  const cleaned = digUp(togglePick(untouched, rust), ["rust-target"]);
  assert.equal(cleaned.picked.size, 0);
  assert.equal(togglePick(cleaned, rust).picked.size, 0);
  assert.deepEqual(plan(everything), []);
});

test(".NET output frees less than its size, and other finds free all of it", () => {
  const find = (id: FindId) => READY.filter((find) => find.id === id);
  assert.equal(freed(find("dotnet")), 2.2);
  assert.equal(freed(find("rust-target")), 14.2);
  assert.equal(freed(READY), 76.9);
});
