import { test } from "node:test";
import assert from "node:assert/strict";
import { nextDelayMs } from "./connection.ts";

test("backoff 1 s, 2 s, 4 s puis plafond 5 s", () => {
  assert.deepEqual([0, 1, 2, 3, 9].map(nextDelayMs), [1000, 2000, 4000, 5000, 5000]);
});
