// REFERENCE OF THE 3D IMPORT ("Convert 3D model to 2D") for the twin test of the native trial app (native/src/modelcore.rs,
// native/src/stlwin.rs). The window and the insert live in src-ui/stlw.rs and src-ui/stlins.rs (WebAssembly, need the
// browser); here they run headless with the app's own code:
// - reading: parseStl (stlLoader.ts), meshInRust (importers/meshRust.ts) for 3MF and OBJ, weldMesh (stlMesh.ts)
// - the window (as in stlw.rs): view, automatic height (stl_run "best"), slider 0…1000, the slice at that height and
//   "split automatically" (stl_run "features" – the same stlslice.rs the window calls directly)
// - the insert (as in stlins.rs slice_to_shapes / features_to_shapes / after_mesh): createPolyline (shapeTransform.ts),
//   assignPartGroups (editor/parts.ts) and the console lines
// New ids are random in the app: they are numbered in order of appearance here and in the test.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/model-import-fixtures.ts
// writes native/tests/fixtures/model-import-twins.json; `cd native && cargo test --release model` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface ModelCase extends Case {
  file: string; data: string; view: string; height: "auto" | number; pct: number; holes: boolean; feat: boolean;
  /** "Re-import drawing": contours stay in model coordinates, run "file" (stlins.rs with re) */
  re?: boolean;
}

// ------------------------------------------------------------------ meshes (triangles, 9 numbers each)
type Tri = number[];
/** box as triangles, outward facing */
function box(x0: number, y0: number, z0: number, x1: number, y1: number, z1: number): Tri[] {
  const p = (i: number) => [i & 1 ? x1 : x0, i & 2 ? y1 : y0, i & 4 ? z1 : z0];
  const quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
  const out: Tri[] = [];
  for (const q of quads) for (const t of [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]) out.push([...p(t[0]), ...p(t[1]), ...p(t[2])]);
  return out;
}
/** a plate with a square through hole and a square pocket (closed, watertight) built from boxes on a grid:
 * cells of the grid are filled to the plate top, to the pocket floor or left empty */
function plate(): Tri[] {
  const xs = [0, 10, 18, 30, 40, 52, 60], ys = [0, 8, 16, 24];
  // 0 = empty (hole), 1 = full height, 2 = pocket floor
  const kind = (i: number, j: number) => (i === 1 && j === 1 ? 0 : i === 4 && j === 1 ? 2 : 1);
  const H = 6, F = 3.5;
  const out: Tri[] = [];
  // a closed mesh from heights: tops, bottoms and the walls between cells of different height
  const h = (i: number, j: number) => (i < 0 || j < 0 || i >= xs.length - 1 || j >= ys.length - 1 ? 0 : [0, H, F][kind(i, j)]);
  const quad = (a: number[], b: number[], c: number[], d: number[]) => { out.push([...a, ...b, ...c]); out.push([...a, ...c, ...d]); };
  for (let i = 0; i < xs.length - 1; i++) for (let j = 0; j < ys.length - 1; j++) {
    const z = h(i, j);
    if (!z) continue;
    const [x0, x1, y0, y1] = [xs[i], xs[i + 1], ys[j], ys[j + 1]];
    quad([x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]);
    quad([x0, y0, 0], [x0, y1, 0], [x1, y1, 0], [x1, y0, 0]);
    // walls towards lower neighbours (from the neighbour's height up to this one)
    const wall = (n: number, a: number[], b: number[]) => { if (n < z) quad([a[0], a[1], n], [b[0], b[1], n], [b[0], b[1], z], [a[0], a[1], z]); };
    wall(h(i, j - 1), [x0, y0], [x1, y0]);
    wall(h(i + 1, j), [x1, y0], [x1, y1]);
    wall(h(i, j + 1), [x1, y1], [x0, y1]);
    wall(h(i - 1, j), [x0, y1], [x0, y0]);
  }
  return out;
}
const f32 = (v: number) => Math.fround(v);
function stlBinary(tris: Tri[]): Buffer {
  const b = Buffer.alloc(84 + tris.length * 50);
  b.writeUInt32LE(tris.length, 80);
  tris.forEach((t, i) => t.forEach((v, k) => b.writeFloatLE(f32(v), 84 + i * 50 + 12 + k * 4)));
  return b;
}
function stlAscii(tris: Tri[]): Buffer {
  let s = "solid part\n";
  for (const t of tris) {
    s += " facet normal 0 0 0\n  outer loop\n";
    for (let k = 0; k < 9; k += 3) s += `   vertex ${t[k]} ${t[k + 1]} ${t[k + 2]}\n`;
    s += "  endloop\n endfacet\n";
  }
  return Buffer.from(s + "endsolid part\n");
}
function obj(tris: Tri[]): Buffer {
  let s = "# test\n";
  for (const t of tris) for (let k = 0; k < 9; k += 3) s += `v ${t[k]} ${t[k + 1]} ${t[k + 2]}\n`;
  tris.forEach((_, i) => { s += `f ${i * 3 + 1} ${i * 3 + 2} ${i * 3 + 3}\n`; });
  return Buffer.from(s);
}
// CRC-32 for the zip of a 3MF (stored, no compression)
const CRC = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
const crc32 = (b: Buffer) => { let c = 0xffffffff; for (const x of b) c = CRC[(c ^ x) & 0xff] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
function zip(files: [string, Buffer][]): Buffer {
  const parts: Buffer[] = [], central: Buffer[] = [];
  let at = 0;
  for (const [name, data] of files) {
    const n = Buffer.from(name), c = crc32(data);
    const h = Buffer.alloc(30); h.writeUInt32LE(0x04034b50, 0); h.writeUInt16LE(20, 4); h.writeUInt32LE(c, 14); h.writeUInt32LE(data.length, 18); h.writeUInt32LE(data.length, 22); h.writeUInt16LE(n.length, 26);
    const d = Buffer.alloc(46); d.writeUInt32LE(0x02014b50, 0); d.writeUInt16LE(20, 4); d.writeUInt16LE(20, 6); d.writeUInt32LE(c, 16); d.writeUInt32LE(data.length, 20); d.writeUInt32LE(data.length, 24); d.writeUInt16LE(n.length, 28); d.writeUInt32LE(at, 42);
    parts.push(h, n, data); central.push(d, n);
    at += 30 + n.length + data.length;
  }
  const cd = Buffer.concat(central);
  const e = Buffer.alloc(22); e.writeUInt32LE(0x06054b50, 0); e.writeUInt16LE(files.length, 8); e.writeUInt16LE(files.length, 10); e.writeUInt32LE(cd.length, 12); e.writeUInt32LE(at, 16);
  return Buffer.concat([...parts, cd, e]);
}
function threeMf(tris: Tri[]): Buffer {
  const verts: string[] = [], faces: string[] = [];
  tris.forEach((t, i) => {
    for (let k = 0; k < 9; k += 3) verts.push(`<vertex x="${t[k]}" y="${t[k + 1]}" z="${t[k + 2]}"/>`);
    faces.push(`<triangle v1="${i * 3}" v2="${i * 3 + 1}" v3="${i * 3 + 2}"/>`);
  });
  const model = `<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1" type="model"><mesh><vertices>${verts.join("")}</vertices><triangles>${faces.join("")}</triangles></mesh></object></resources><build><item objectid="1"/></build></model>`;
  return zip([["3D/3dmodel.model", Buffer.from(model)]]);
}

const P = plate();
const empty = { format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes: [], machineMode: "mill" };
const c = (name: string, lang: string, file: string, data: Buffer, o: Partial<ModelCase> = {}): ModelCase =>
  ({ name, lang, settings: {}, project: empty, file, data: data.toString("base64"), view: "top", height: "auto", pct: 100, holes: true, feat: false, ...o });

const CASES: ModelCase[] = [
  c("plate-binary-auto", "en", "plate.stl", stlBinary(P)),
  c("plate-ascii-50-noholes-de", "de", "Platte.STL", stlAscii(P), { pct: 50, holes: false }),
  c("plate-front-height", "fr", "plate.stl", stlBinary(P), { view: "front", height: 120 }),
  c("plate-pocket-level", "en", "plate.stl", stlBinary(P), { height: 900, pct: 125 }),
  c("plate-features", "en", "plate.stl", stlBinary(P), { feat: true }),
  c("plate-features-scaled-it", "it", "plate.stl", stlBinary(P), { feat: true, pct: 40 }),
  c("plate-obj", "nl", "plate.obj", obj(P)),
  c("plate-3mf-bottom", "pl", "plate.3mf", threeMf(P), { view: "bottom" }),
  c("open-box", "es", "open.stl", stlBinary(box(0, 0, 0, 20, 10, 5).slice(0, 10))),
  c("plate-reimport", "en", "plate.stl", stlBinary(P), { re: true, pct: 50 }),
  c("plate-reimport-features", "en", "plate.stl", stlBinary(P), { re: true, feat: true, pct: 80 }),
  c("small-stl", "en", "tiny.stl", Buffer.from("solid")),
  c("broken-obj", "en", "bad.obj", Buffer.from("v 1 2 3\nf 1 2 9\n")),
];

async function runCase(cs: ModelCase) {
  const { i18n } = await setupCase(cs);
  const t = i18n.t;
  const SM = await import("../../src/stlLoader.ts");
  const { meshInRust } = await import("../../src/importers/meshRust.ts");
  const { rustNow, rustNowRaw } = await import("../../src/wasm/rustNow.ts");
  const { createPolyline } = await import("../../src/shapeTransform.ts");
  const { assignPartGroups } = await import("../../src/editor/parts.ts");
  const { stampImport } = await import("../../src/reimportMatch.ts");
  // origin record as in stlins.rs: run = newId (fixed here; the native test uses the same), re-import: "file" and raw
  const runId = cs.re ? "file" : "RUN";
  const bytes = new Uint8Array(Buffer.from(cs.data, "base64"));
  const log: string[] = [];
  // open_bytes / after_mesh in stlins.rs
  const ext = cs.file.split(".").pop()!.toLowerCase();
  let mesh: any;
  try {
    if (ext === "3mf" || ext === "obj") {
      mesh = await meshInRust(ext, bytes);
      if (ext === "obj") log.push(t("m3d.objUnits"));
    } else mesh = SM.parseStl(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength));
  } catch (e: any) {
    return { log, error: t("stl.loadError", { e: e.message }) };
  }
  const w = SM.weldMesh(mesh);
  const size = mesh.max.map((m: number, i: number) => (m - mesh.min[i]).toFixed(1));
  const fmt = mesh.format === "ascii" ? t("stl.ascii") : mesh.format === "binary" ? t("stl.binary") : String(mesh.format).toUpperCase();
  log.push(t("stl.loaded", { n: mesh.triangleCount, fmt, x: size[0], y: size[1], z: size[2] }));
  // the window's own copy of the welded mesh (stl_open), then the steps of stlw.rs
  const nv = w.x.length, nt = w.tris.length / 3;
  const raw = new Uint8Array(8 + nv * 24 + nt * 12), dv = new DataView(raw.buffer);
  dv.setUint32(0, nv, true); dv.setUint32(4, nt, true);
  [w.x, w.y, w.z].forEach((a: ArrayLike<number>, k: number) => { for (let i = 0; i < nv; i++) dv.setFloat64(8 + (k * nv + i) * 8, a[i], true); });
  for (let i = 0; i < nt * 3; i++) dv.setUint32(8 + nv * 24 + i * 4, w.tris[i], true);
  if (!(rustNowRaw("stl_open", raw) as any)?.ok) throw new Error("stl_open");
  const run = (op: string, extra: Record<string, unknown> = {}) => rustNow<any>("stl_run", { view: cs.view, op, ...extra });
  const { minW: lo, maxW: hi } = run("range");
  // apply_view: automatic height → slider (set_slider_to_height), or a slider position like a click on "bottom" etc.
  const span = hi - lo;
  const slider = cs.height === "auto" ? (span > 0 ? Math.round(((run("best") - lo) / span) * 1000) : 500) : cs.height;
  const height = lo + (hi - lo) * (parseInt(String(slider), 10) / 1000);
  const p = cs.pct / 100;
  const MM = 2, MARGIN = 10;
  const fileFrame = (minU: number, minV: number) => [1, 0, 0, 1, (minU * p - MARGIN) * MM, (minV * p - MARGIN) * MM];
  const place = (pts: any[], minU: number, minV: number) => {
    const m = fileFrame(minU, minV);
    return pts.map(q => {
      const b = { x: ((q.u - minU) * p + MARGIN) * MM, y: ((q.v - minV) * p + MARGIN) * MM };
      return cs.re ? { x: m[0] * b.x + m[2] * b.y + m[4], y: m[1] * b.x + m[3] * b.y + m[5] } : b;
    });
  };
  let shapes: any[] = [];
  if (cs.feat) {
    const f = run("features");
    for (const k of ["minU", "minV"]) if (f[k] === null || f[k] === undefined) f[k] = Infinity;
    if (f.features.length) {
      const order: Record<string, number> = { pocket: 0, inside: 1, outside: 2 };
      const list = [...f.features].sort((a, b) => order[a.kind] - order[b.kind] || a.depth - b.depth);
      const cut = { v: cs.view, h: 0, p: cs.pct, holes: true, feat: true };
      for (const x of list) {
        const s = createPolyline(place(x.points, f.minU, f.minV), true, x.kind, { source: cs.file, millingDepth: -+(x.depth * p).toFixed(3) });
        stampImport(s, cs.re ? null : fileFrame(f.minU, f.minV) as any, { f: runId, m: cut, d: s.millingDepth });
        shapes.push(s);
      }
      assignPartGroups(shapes);
      const n = (k: string) => shapes.filter(s => s.millingMode === k).length;
      log.push(t("stl.featInserted", { o: n("outside"), h: n("inside"), p: n("pocket") }));
    }
  } else {
    const sl = run("slice", { height });
    if (sl.loops.length) {
      const cut = { v: cs.view, h: sl.height - lo, p: cs.pct, holes: cs.holes, feat: false };
      for (const l of sl.loops) {
        if (l.isHole && !cs.holes) continue;
        const s = createPolyline(place(l.points, sl.minU, sl.minV), l.closed, !l.closed ? "on-line" : l.isHole ? "inside" : "outside", { source: cs.file });
        stampImport(s, cs.re ? null : fileFrame(sl.minU, sl.minV) as any, { f: runId, m: cut });
        shapes.push(s);
      }
      assignPartGroups(shapes);
      let msg = t("stl.inserted", { view: t(`stl.view.${cs.view}`), h: (sl.height - lo).toFixed(2), pct: cs.pct, outer: sl.outerCount, holes: cs.holes ? sl.holeCount : 0 });
      if (sl.openCount) msg += " " + t("stl.insertedOpen", { n: sl.openCount });
      log.push(msg);
    }
  }
  // ids in order of appearance
  shapes = JSON.parse(JSON.stringify(shapes));
  const ids = new Map<string, string>(), groups = new Map<string, string>();
  for (const s of shapes) {
    ids.set(s.id, "#" + (ids.size + 1)); s.id = ids.get(s.id);
    if (typeof s.groupId === "string") { if (!groups.has(s.groupId)) groups.set(s.groupId, "g#" + (groups.size + 1)); s.groupId = groups.get(s.groupId); }
  }
  return { log, lo, hi, slider, cutAt: height, shapes };
}

const main = !!process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
const at = process.argv.indexOf("--case");
if (at >= 0) {
  let seed = 7;
  Math.random = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
  process.stdout.write("\u0001" + JSON.stringify(await runCase(CASES[Number(process.argv[at + 1])])));
} else if (main) {
  const out = CASES.map((cs, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${cs.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${cs.name}: ${res.error ?? `${res.shapes.length} shapes`} – ${res.log.at(-1) ?? ""}`);
    const { project: _p, settings: _s, ...rest } = cs;
    return { ...rest, ...res };
  });
  writeFileSync(new URL("./fixtures/model-import-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
