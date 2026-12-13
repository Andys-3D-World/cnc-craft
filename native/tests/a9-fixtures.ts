// REFERENCE OF THE SMALL HELPERS (package A9) for the twin tests of the native trial app (native/src/imgtools.rs …).
// Image mask and image split of the app are src-ui/edcmd.rs (image_mask, image_split) and src/raster/imageShape.ts
// (toImageUV, splitImage → cutOut); "to image" is src-ui/edtools.rs (open_to_image_dialog) with src/editor/toImage.ts
// (rasterPlan). The few lines of the windows between the app's own functions are written out below in the same order.
// Pixels are not compared (the browser canvas paints them): the piece's `src` is left out on both sides.
// Ids come from a fixed random sequence, so the file is the same each run.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/a9-fixtures.ts
// writes native/tests/fixtures/a9-twins.json; `cd native && cargo test --release a9` (and imgtools) compares.
import { writeFileSync } from "node:fs";
import { setupCase } from "./gcode-fixtures.ts";

let seed = 20261213;
Math.random = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };

const project = { format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes: [], machineMode: "laser" };
await setupCase({ name: "a9", lang: "en", settings: {}, project });
const ST = await import("../../src/shapeTransform.ts");
const IS = await import("../../src/raster/imageShape.ts");
const { rustNow } = await import("../../src/wasm/rustNow.ts");
const { rasterPlan, MAX_IMAGE_PX } = await import("../../src/editor/toImage.ts");
const { presetSettings, NO_ADJUST } = await import("../../src/raster/dither.ts");

// ------------------------------------------------------------------ image mask, image split
const W = 40, H = 30;
const raster = presetSettings("photo").raster;
const image: any = {
  id: "img1", type: "image", points: [{ x: 20, y: 20 }, { x: 120, y: 20 }, { x: 120, y: 95 }, { x: 20, y: 95 }],
  x: 0, y: 0, w: 0, h: 0, rotation: 0, millingMode: "on-line", millingDepth: -2, source: "a.png",
  img: { src: "data:image/png;base64,AAAA", pw: W, ph: H, preset: "photo", raster, adjust: { ...NO_ADJUST }, interval: 0.1, minPower: 0, overscan: 2 },
  groupId: "g1", gen: { kind: "x" },
};
ST.updatePolylineBounds(image);
const shapes = [
  image,
  ST.createCircle(60, 55, 20),
  ST.createPolyline(ST.makeRectPoints(80, 30, 110, 80), true, "outside"),
  ST.createPolyline([{ x: 70, y: 10 }, { x: 72, y: 110 }], false, "on-line"),
  ST.createPolyline([{ x: 10, y: 60 }, { x: 130, y: 58 }], false, "on-line"),
];

// image_mask with the image, the circle and the rectangle (edcmd.rs)
const rings = [shapes[1], shapes[2]].flatMap(s => ST.shapeToPaths(s).filter((p: any) => p.closed && p.pts.length >= 3).map((p: any) => p.pts));
const mask = rings.map(r => r.map((q: any) => IS.toImageUV(image, q)));

// image_split of the image masked by the circle alone, with the two lines (edcmd.rs → splitImage → cutOut)
const masked = JSON.parse(JSON.stringify(image));
masked.img = { ...masked.img, mask: ST.shapeToPaths(shapes[1]).filter((p: any) => p.closed).map((p: any) => p.pts.map((q: any) => IS.toImageUV(image, q))) };
const cu: number[] = [], cv: number[] = [];
for (const l of [shapes[3], shapes[4]]) {
  const p = ST.shapeToPaths(l).find((q: any) => !q.closed)!.pts;
  const a = IS.toImageUV(masked, p[0]), b = IS.toImageUV(masked, p[p.length - 1]);
  if (Math.abs(b.u - a.u) < Math.abs(b.v - a.v)) cu.push((a.u + b.u) / 2); else cv.push((a.v + b.v) / 2);
}
const cuts: any = rustNow("img_geo", { op: "cuts", u: cu, v: cv });
const pieces: any[] = [];
for (let i = 0; i < cuts.us.length - 1; i++) for (let j = 0; j < cuts.vs.length - 1; j++) {
  const s = masked, img = s.img;
  const r: any = rustNow("img_geo", { op: "piece", points: s.points, u0: cuts.us[i], u1: cuts.us[i + 1], v0: cuts.vs[j], v1: cuts.vs[j + 1], W, H, ...(img.mask ? { mask: img.mask } : {}) });
  const { pw, ph, mask } = r;
  const piece: any = { ...JSON.parse(JSON.stringify(s)), id: ST.newId(), points: r.points,
    img: { ...JSON.parse(JSON.stringify({ ...img, src: "" })), src: "", pw, ph, ...(mask ? { mask } : {}) } };
  delete piece.groupId;
  delete piece.gen;
  ST.updatePolylineBounds(piece);
  pieces.push(piece);
}

// ------------------------------------------------------------------ to image: picture size for the circle, rectangle and line
const b = ST.groupBounds([shapes[1], shapes[2], shapes[3]])!;
const toImage = [254, 100, 3000, 25].map(dpi => {
  const p = rasterPlan(b, dpi, MAX_IMAGE_PX);
  return { dpi, plan: { pw: p.pw, ph: p.ph, dpi: p.dpi, intervalMm: p.intervalMm, limited: p.limited } };
});
const bwImg = { preset: "bw", raster: presetSettings("bw").raster, adjust: { ...NO_ADJUST }, interval: 0.1 };

const out = { image: { shapes, mask, cuts: [cu, cv], W, H, pieces }, toImage, bwImg };
writeFileSync(new URL("./fixtures/a9-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
console.log(`a9: mask ${mask.length} rings, ${pieces.length} pieces, toImage ${toImage.map(t => t.plan.pw + "x" + t.plan.ph).join(" ")}`);
