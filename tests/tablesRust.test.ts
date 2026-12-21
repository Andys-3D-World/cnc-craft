// Data tables that moved from TypeScript to Rust (command `table`, src-wasm/tables.rs): machine profiles and brands,
// icons, bundled fonts, post-processors, ready-made lathe tools, belt and chain sizes, the shape library.
// tests/fixtures/tables-pinned.json.gz was written once from the TypeScript tables (src/machines/profiles.ts,
// src/ui/icons.ts, src/editor/fonts.ts, src/post/posts.ts, src/lathe/lathePresets.ts, src/drives.ts,
// src/editor/shapeLibrary.ts, src/ui/emojiMap.ts, src/laserPresets.ts, src/plasmaPresets.ts, src/editor/nameIcons.ts,
// src/gcodeRef.ts at commit cbb5041a); Rust must still give exactly these values.
import { test } from "node:test";
import assert from "node:assert/strict";
import { rust } from "./rustGen.ts";
import { pinned } from "./pinned.ts";

const want = pinned<Record<string, any>>("tables");
const table = (name: string) => rust<any>("table", { name });

test("machine profiles and brands", () => {
  assert.deepEqual(table("profiles"), want.profiles);
  assert.deepEqual(table("brands"), want.brands);
});

test("icons (names in the same order, every svg body the same)", () => {
  const got = table("icons");
  // icons added since the fixture was written
  for (const name of ["own", "dimNames", "strips", "standee", "surfPattern", "samplePics"]) {
    assert.match(got[name], /^<(path|circle|rect)/);
    delete got[name];
  }
  assert.deepEqual(Object.keys(got), Object.keys(want.icons));
  assert.deepEqual(got, want.icons);
});

test("bundled fonts", () => {
  assert.deepEqual(table("fonts"), want.fonts);
});

test("post-processors", () => {
  assert.deepEqual(table("posts"), want.posts);
});

test("lathe presets", () => {
  assert.deepEqual(table("lathePresets"), want.lathe);
});

test("belt and chain sizes", () => {
  const d = table("drives");
  assert.deepEqual(d.belts, want.belts);
  assert.deepEqual(d.beltProfiles, Object.keys(want.belts));
  assert.deepEqual(d.chains, want.chains);
});

test("laser and plasma material presets", () => {
  const l = table("laserPresets");
  assert.deepEqual(l.kinds, want.laser.kinds);
  assert.deepEqual(l.refWatt, want.laser.refWatt);
  assert.deepEqual(l.lineInterval, want.laser.lineInterval);
  assert.deepEqual(l.presets, want.laser.presets);
  assert.deepEqual(table("plasmaPresets"), want.plasma);
});

test("name generator icons and the G-code reference list", () => {
  assert.deepEqual(table("nameIcons"), want.nameIcons);
  assert.deepEqual(table("gcodeRef"), want.gcodeRef);
});

test("emoji map: same emoji in the same order, same colours", () => {
  const e = table("emoji");
  assert.deepEqual(Object.keys(e.icons), Object.keys(want.emoji));
  assert.deepEqual(e.icons, want.emoji);
  assert.deepEqual(e.colors, want.iconColors);
});

test("shape library paths (src-wasm/shapelib.rs) equal the old TypeScript list character by character", () => {
  const r = rust<{ shapes: { id: string; cat: string; d: string }[]; cats: string[] }>("shape_lib", {});
  assert.deepEqual(r.cats, ["basic", "stars", "symbols", "maker"]);
  assert.equal(r.shapes.length, want.shapes.length);
  for (let i = 0; i < want.shapes.length; i++) assert.deepEqual(r.shapes[i], want.shapes[i], want.shapes[i].id);
});
