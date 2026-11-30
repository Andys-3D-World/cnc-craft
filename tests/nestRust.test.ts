// Nesting: the window draws the part grids (src/editor/nest.ts), the placement search runs only in Rust
// (src-tauri/src/nest.rs, here in the WebAssembly build). Here a small stand-in canvas fills and strokes pixel by pixel.
// The search input and Rust's answer are pinned in tests/fixtures/nest-cases.json.gz (pinned when TypeScript still
// searched too – both gave the same); `cargo test same_nest_placement` runs the same jobs.
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/nestRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// Pfade ohne Endung und JSON ohne Attribut wie unter Vite (wie in nodeGraph.test.ts)
registerHooks({
  resolve(spec, ctx, next) {
    if (spec.startsWith(".") && ctx.parentURL?.includes("/src/") && !/\.\w+$/.test(spec)) {
      const p = pathResolve(dirname(fileURLToPath(ctx.parentURL)), spec);
      if (existsSync(p + ".ts")) return { url: pathToFileURL(p + ".ts").href, shortCircuit: true };
    }
    return next(spec, ctx);
  },
  load(url, ctx, next) {
    if (url.endsWith(".json")) return { format: "module", source: "export default " + readFileSync(fileURLToPath(url), "utf8"), shortCircuit: true };
    if (url.endsWith(".ts") && url.includes("/src/")) return {
      format: "module", shortCircuit: true,
      source: ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText
    };
    return next(url, ctx);
  }
});

// ---- kleine Ersatz-Leinwand: Pixel gilt als bemalt, wenn seine Mitte in der Fläche bzw. nahe der Linie liegt ----
type P2 = [number, number];
class FakeCtx {
  data = new Uint8ClampedArray(0); w = 0; h = 0; lineWidth = 1;
  fillStyle = ""; strokeStyle = ""; lineJoin = ""; lineCap = "";
  private subs: { pts: P2[]; closed: boolean }[] = [];
  private cur: { pts: P2[]; closed: boolean } | null = null;
  resize(w: number, h: number) { this.w = w; this.h = h; this.data = new Uint8ClampedArray(w * h * 4); }
  setTransform() {}
  clearRect() { this.data.fill(0); }
  beginPath() { this.subs = []; this.cur = null; }
  moveTo(x: number, y: number) { this.cur = { pts: [[x, y]], closed: false }; this.subs.push(this.cur); }
  lineTo(x: number, y: number) { if (!this.cur) this.moveTo(x, y); else this.cur.pts.push([x, y]); }
  closePath() { if (this.cur) this.cur.closed = true; }
  private paint(x0: number, y0: number, x1: number, y1: number, on: (x: number, y: number) => boolean) {
    const a = Math.max(0, Math.floor(x0)), b = Math.min(this.w - 1, Math.ceil(x1)), c = Math.max(0, Math.floor(y0)), d = Math.min(this.h - 1, Math.ceil(y1));
    for (let y = c; y <= d; y++) for (let x = a; x <= b; x++) if (on(x + 0.5, y + 0.5)) this.data[(y * this.w + x) * 4 + 3] = 255;
  }
  private box(pts: P2[], pad: number) {
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const [x, y] of pts) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
    return [x0 - pad, y0 - pad, x1 + pad, y1 + pad] as const;
  }
  fill(rule: "nonzero" | "evenodd" = "nonzero") {
    const all = this.subs.flatMap(s => s.pts);
    if (!all.length) return;
    const [x0, y0, x1, y1] = this.box(all, 1);
    this.paint(x0, y0, x1, y1, (px, py) => {
      let wind = 0, cross = 0;
      for (const s of this.subs) for (let i = 0; i < s.pts.length; i++) {
        const [ax, ay] = s.pts[i], [bx, by] = s.pts[(i + 1) % s.pts.length];
        if ((ay <= py) !== (by <= py)) {
          const x = ax + (py - ay) / (by - ay) * (bx - ax);
          if (x > px) { cross++; wind += by > ay ? 1 : -1; }
        }
      }
      return rule === "evenodd" ? cross % 2 === 1 : wind !== 0;
    });
  }
  private segs(): [P2, P2][] {
    const out: [P2, P2][] = [];
    for (const s of this.subs) {
      for (let i = 1; i < s.pts.length; i++) out.push([s.pts[i - 1], s.pts[i]]);
      if (s.closed && s.pts.length > 1) out.push([s.pts[s.pts.length - 1], s.pts[0]]);
      if (s.pts.length === 1) out.push([s.pts[0], s.pts[0]]);
    }
    return out;
  }
  private strokeSegs(segs: [P2, P2][]) {
    const r = this.lineWidth / 2;
    for (const [[ax, ay], [bx, by]] of segs) {
      const [x0, y0, x1, y1] = this.box([[ax, ay], [bx, by]], r + 1);
      const dx = bx - ax, dy = by - ay, l2 = dx * dx + dy * dy;
      this.paint(x0, y0, x1, y1, (px, py) => {
        const t = l2 ? Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / l2)) : 0;
        return Math.hypot(px - ax - t * dx, py - ay - t * dy) <= r;
      });
    }
  }
  stroke() { this.strokeSegs(this.segs()); }
  fillRect(x: number, y: number, w: number, h: number) { this.paint(x, y, x + w, y + h, (px, py) => px >= x && px <= x + w && py >= y && py <= y + h); }
  strokeRect(x: number, y: number, w: number, h: number) { this.strokeSegs([[[x, y], [x + w, y]], [[x + w, y], [x + w, y + h]], [[x + w, y + h], [x, y + h]], [[x, y + h], [x, y]]]); }
  getImageData() { return { data: this.data }; }
}
class FakeCanvas {
  ctx = new FakeCtx(); private _w = 0; private _h = 0;
  get width() { return this._w; } set width(v: number) { this._w = v; this.ctx.resize(this._w, this._h); }
  get height() { return this._h; } set height(v: number) { this._h = v; this.ctx.resize(this._w, this._h); }
  getContext() { return this.ctx; }
}

const store = new Map<string, string>();
const G = globalThis as any;
G.localStorage ??= { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) };
G.window ??= { dispatchEvent() {}, addEventListener() {} };
G.window.cncState = { shapes: [], selectedShapeIds: [] };
G.CustomEvent ??= class { type: string; constructor(type: string) { this.type = type; } };
G.Event ??= class { type: string; constructor(type: string) { this.type = type; } };
G.document ??= { getElementById: () => null, createElement: (t: string) => (t === "canvas" ? new FakeCanvas() : {}), addEventListener() {} };

const rn = await import("../src/wasm/rustNow.ts");
assert.ok(await rn.loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm – npm test builds it");
const nest = await import("../src/editor/nest.ts");
const st = await import("../src/shapeTransform.ts");
const stock = await import("../src/stock.ts");
const file = new URL("./fixtures/nest-cases.json.gz", import.meta.url);

const PX = st.MM_TO_PIXEL;
let n = 0;
const poly = (l: [number, number][], extra: Record<string, unknown> = {}) => ({ ...st.createPolyline(l.map(([x, y]) => ({ x: x * PX, y: y * PX })), true, "outside"), id: "s" + ++n, ...extra });
const rect = (x: number, y: number, w: number, h: number, extra: Record<string, unknown> = {}) => poly([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], extra);
const circle = (x: number, y: number, r: number, extra: Record<string, unknown> = {}) => ({ ...st.createCircle(x * PX, y * PX, r * PX, "inside"), id: "s" + ++n, ...extra });
const copy = (v: unknown) => JSON.parse(JSON.stringify(v));

test("nesting: pinned placement for Rust (nest-cases.json.gz)", () => {
  const cases: { name: string; job: unknown; want: unknown }[] = [];
  const run = (name: string, shapes: any[], opts: any, moving?: (s: any[]) => any[], container?: any) => {
    const list = copy(shapes);
    const box = container ? copy(container) : undefined;
    G.window.cncState = { shapes: box ? [...list, box] : list, selectedShapeIds: [] };
    let rec: any = null;
    const only = moving ? moving(list) : undefined;
    nest.nestShapes({ gapMm: 2, marginMm: 3, rotate: "none", holes: false, anchor: "bl", dir: "right", ...opts, ...(box ? { container: box } : {}) }, only, undefined, r => { rec = r; });
    assert.ok(rec, name + ": no record");
    const { result, ...job } = rec;
    cases.push({ name, job: copy(job), want: copy(result) });
    // in the app Rust's answer is laid down by nestApply: with the window's answer it must give exactly the same shapes
    const again = copy(shapes), box2 = container ? copy(container) : undefined;
    G.window.cncState = { shapes: box2 ? [...again, box2] : again, selectedShapeIds: [] };
    nest.nestWithAnswer({ gapMm: 2, marginMm: 3, rotate: "none", holes: false, anchor: "bl", dir: "right", ...opts, ...(box2 ? { container: box2 } : {}) },
      moving ? moving(again) : undefined, undefined, copy(result));
    assert.deepEqual(copy(again), copy(list), name + ": shapes laid down from the answer");
  };

  const parts = () => [rect(10, 10, 40, 25), rect(60, 10, 40, 25), rect(120, 10, 30, 30), circle(200, 30, 12), poly([[10, 80], [70, 80], [40, 130]]), rect(100, 100, 15, 60)];
  const copies = () => Array.from({ length: 8 }, (_, i) => rect(10 + i * 30, 200, 20, 12));
  const frame = () => [rect(20, 20, 120, 80, { groupId: "F" }), rect(40, 40, 30, 30, { groupId: "F" }), rect(200, 50, 20, 20)];
  for (const anchor of nest.NEST_ANCHORS) for (const dir of ["right", "up"] as const) run(`parts ${anchor} ${dir}`, parts(), { anchor, dir });
  for (const dir of ["left", "down"] as const) run(`parts tr ${dir}`, parts(), { anchor: "tr", dir });
  for (const rotate of ["90", "45"] as const) run(`parts turned ${rotate}`, parts(), { rotate });
  run("parts auto turn", [poly([[0, 0], [80, 10], [70, 40], [-5, 30]]), rect(100, 100, 50, 10)], { rotate: "auto" });
  run("copies share the last spot", copies(), {});
  run("copies centred", copies(), { anchor: "mc" });
  run("no gap, no margin", parts(), { gapMm: 0, marginMm: 0 });
  run("big gap and margin", parts(), { gapMm: 12, marginMm: 25 });
  run("too many parts", Array.from({ length: 30 }, (_, i) => rect(0, i * 5, 90, 60)), {});
  run("part in a hole", [...frame(), rect(230, 200, 20, 20)], { holes: true });
  run("no holes", [...frame(), rect(230, 200, 20, 20)], { holes: false });
  // Teile bilden: eine lose Form im Loch gehört zum Teil drumherum, gleich große Kopien übereinander nicht
  run("loose hole joins its part", [rect(20, 20, 100, 60), circle(50, 50, 8), rect(60, 30, 10, 10), rect(200, 200, 10, 10), circle(240, 240, 3)], { holes: true });
  run("copies on top of each other", [rect(20, 20, 50, 30), rect(20, 20, 50, 30), rect(20.01, 20, 49.99, 30)], {});
  run("open outline holds nothing", [{ ...st.createPolyline([{ x: 0, y: 0 }, { x: 200, y: 0 }, { x: 200, y: 200 }, { x: 0, y: 200 }], false, "on-line"), id: "open1" }, rect(50, 50, 20, 20)], {});
  run("obstacles stay", parts(), {}, l => l.slice(0, 3));
  run("obstacles ignored", parts(), { ignoreBed: true }, l => l.slice(0, 3));
  run("in a remnant", parts().slice(0, 4), { marginMm: 2 }, l => l, poly([[0, 0], [200, 0], [200, 120], [120, 160], [0, 160]], { id: "box" }));
  run("in a remnant with a hole", parts().slice(0, 3), {}, l => l.slice(0, 3), poly([[0, 0], [180, 0], [180, 180], [0, 180]], { id: "box2" }));
  run("lines and an image", [{ ...st.createPolyline([{ x: 0, y: 0 }, { x: 100, y: 40 }], false, "on-line"), id: "ln" }, { type: "image", id: "img", x: 20, y: 20, w: 60, h: 40, points: [{ x: 20, y: 20 }, { x: 80, y: 20 }, { x: 80, y: 60 }, { x: 20, y: 60 }] }, rect(5, 5, 10, 10)], { rotate: "90" });

  // ties, a blocked centre shift, many parts that do not fit, mirrored starts with failures
  run("ties: same top, the left one wins", [rect(10, 10, 30, 20), rect(60, 10, 30, 20), rect(110, 10, 30, 20), rect(10, 60, 30, 20)], { gapMm: 0 });
  run("centre blocked by an obstacle", copies(), { anchor: "mc" }, l => l.slice(0, 7));
  run("centre with lots of room", [rect(10, 10, 20, 20)], { anchor: "mc", dir: "up" });
  run("many parts, some do not fit, turned 90", Array.from({ length: 40 }, (_, i) => rect(0, i * 3, 70, 45)), { rotate: "90" });
  run("many parts, top right, going down", Array.from({ length: 25 }, (_, i) => rect(0, i * 3, 80, 50)), { anchor: "tr", dir: "down" });
  run("auto turn: circle, triangle, slim bar", [circle(30, 30, 20), poly([[0, 100], [90, 100], [10, 160]]), rect(150, 150, 140, 8)], { rotate: "auto" });
  run("45 degrees with holes", [...frame(), poly([[0, 0], [60, 0], [0, 25]])], { rotate: "45", holes: true });
  run("margin larger than the bed allows", parts().slice(0, 2), { marginMm: 140 });
  // obstacles where the parts want to go (in the corner, off the grid) – the parts must go around them
  run("obstacle in the corner", [rect(0, 0, 80, 60), ...parts().slice(0, 4)], { gapMm: 0, marginMm: 0 }, l => l.slice(1));
  run("obstacle off the grid", [rect(3.3, 3.3, 50.2, 40.1), rect(60, 60, 20, 20), rect(90, 60, 20, 20), rect(120, 60, 20, 20)], { gapMm: 0, marginMm: 0 }, l => l.slice(1));
  // a slot only the part turned upright fits in: two turns reach the same top, the one ending further left wins
  for (const hh of [19.5, 19.75, 20, 20.25, 20.5]) run(`slot ${hh}`, [rect(25, 0, 275, hh), rect(100, 100, 40, 20)], { gapMm: 0, marginMm: 0, rotate: "90" }, l => l.slice(1));
  // how parts are formed: empty group id, overlapping but not inside, only open lines
  run("empty group ids", [rect(10, 10, 40, 30, { groupId: "" }), rect(20, 15, 10, 10, { groupId: "" }), rect(100, 10, 30, 30)], {});
  run("overlapping, not inside", [rect(0, 0, 100, 60), rect(90, 20, 30, 20), rect(150, 0, 20, 20)], { holes: true });
  run("only open lines in a part", [{ ...st.createPolyline([{ x: 0, y: 0 }, { x: 40 * PX, y: 10 * PX }], false, "on-line"), id: "ol1", groupId: "G2" },
    { ...st.createPolyline([{ x: 0, y: 20 * PX }, { x: 40 * PX, y: 30 * PX }], false, "on-line"), id: "ol2", groupId: "G2" }, rect(100, 100, 20, 20)], {});

  // rows and columns that fill the bed to the last cell (the last part fits exactly or just not)
  for (const w of [29.0, 29.3, 29.5, 29.6, 29.7, 29.8]) run(`exact fill ${w}`, Array.from({ length: 12 }, (_, i) => rect(0, i * 2, w, 20)), { gapMm: 0, marginMm: 0 });
  for (const w of [29.0, 29.5, 29.7]) run(`exact fill up ${w} high`, Array.from({ length: 12 }, (_, i) => rect(0, i * 2, 20, w)), { gapMm: 0, marginMm: 0, dir: "up" });
  run("empty group ids far apart", [rect(10, 10, 20, 20, { groupId: "" }), rect(200, 150, 20, 20, { groupId: "" }), rect(100, 100, 30, 30)], {});
  run("remnant filled to its slanted edge", Array.from({ length: 14 }, (_, i) => rect(0, i * 2, 25, 25)), { marginMm: 5, gapMm: 1 }, l => l,
    poly([[0, 0], [220, 0], [220, 90], [140, 170], [0, 170]], { id: "box3" }));
  for (const w of [29.85, 29.9, 29.95, 30]) run(`exact fill ${w}`, Array.from({ length: 12 }, (_, i) => rect(0, i * 2, w, w)), { gapMm: 0, marginMm: 0 });
  for (const w of [59.9, 60]) run(`exact fill up ${w}`, Array.from({ length: 6 }, (_, i) => rect(0, i * 2, 20, w)), { gapMm: 0, marginMm: 0, dir: "up" });

  // verbrauchte Platte: kleiner als das Bett, mit belegter Ecke
  stock.applyPlateFromCamera(220, 200, (x, y) => x < 60 && y < 50, "test");
  run("used plate", parts(), {});
  run("used plate centred", copies(), { anchor: "mc", gapMm: 1 });
  stock.newPlate(300, 300);

  assert.ok(cases.length >= 20, "cases: " + cases.length);
  assert.ok(cases.some(c => (c.job as any).stock) && cases.some(c => (c.job as any).outline), "stock and outline must be covered");
  const out = JSON.stringify(cases) + "\n";
  if (process.env.UPDATE_FIXTURES) writeFileSync(file, gzipSync(out, { level: 9 }));
  assert.equal(gunzipSync(readFileSync(file)).toString(), out, "fixture differs – run UPDATE_FIXTURES=1 node --test tests/nestRust.test.ts after a wanted change");
});
