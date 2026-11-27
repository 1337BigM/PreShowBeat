import { test } from "node:test";
import assert from "node:assert/strict";
import { LOGO_SIZE, coverCrop } from "./image.ts";

test("recadrage carré centré d'une photo paysage", () => {
  assert.deepEqual(coverCrop(6000, 4000), { sx: 1000, sy: 0, side: 4000 });
});

test("recadrage d'une image portrait", () => {
  assert.deepEqual(coverCrop(400, 1000), { sx: 0, sy: 300, side: 400 });
});

test("image déjà carrée gardée entière", () => {
  assert.deepEqual(coverCrop(512, 512), { sx: 0, sy: 0, side: 512 });
  assert.equal(LOGO_SIZE, 512);
});
