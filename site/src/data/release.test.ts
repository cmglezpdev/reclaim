import assert from "node:assert/strict";
import { test } from "node:test";
import { parseVersion } from "./release.ts";

test("reads the version of a release", () => {
  assert.equal(parseVersion({ tag_name: "v0.10.2" }), "v0.10.2");
});

test("rejects an answer without a version, such as the rate limit", () => {
  for (const answer of [
    { message: "API rate limit exceeded" },
    { tag_name: "nightly" },
    null,
  ]) {
    assert.throws(() => parseVersion(answer));
  }
});
