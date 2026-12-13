// REFERENCE SHAPES OF THE APP'S DRAWING TOOLS for the twin test of the native trial app (native/src/drawtools.rs).
// The mouse logic lives in src-ui/drawtools.rs (WebAssembly with a JS host); what it calls to build a shape runs here
// headless with the app's own modules: createPolyline/createCircle/createArc/makeRectPoints/makeEllipsePoints/
// makePolygonPoints (src/shapeTransform.ts) and inputsNow (star, slot, ring, centerArc in inputs.rs as WebAssembly),
// with the same steps as finish_drag_draw / handle_arc_click / handle_center_arc_click (Math.hypot, Math.atan2, 15° steps).
// Random ids are numbered in order of appearance here and in the test.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/drawtools-fixtures.ts
// writes native/tests/fixtures/drawtools-twins.json; `cd native && cargo test --release drawtools` compares.
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

registerHooks({
  resolve(spec, ctx, next) {
    if (spec.startsWith(".") && ctx.parentURL?.includes("/src/") && !/\.\w+$/.test(spec)) {
      const p = pathResolve(dirname(fileURLToPath(ctx.parentURL)), spec);
      if (existsSync(p + ".ts")) return { url: pathToFileURL(p + ".ts").href, shortCircuit: true };
    }
    return next(spec, ctx);
  },
  load(url, ctx, next) {
    if (url.endsWith(".ts") && url.includes("/src/")) {
      const source = ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText;
      return { format: "module", shortCircuit: true, source };
    }
    return next(url, ctx);
  }
});

const { loadRustNow } = await import("../../src/wasm/rustNow.ts");
if (!await loadRustNow(readFileSync(new URL("../../public/wasm/cnc_core.wasm", import.meta.url)))) throw new Error("public/wasm/cnc_core.wasm missing – node scripts/buildWasm.mjs");
const T = await import("../../src/shapeTransform.ts");
const { inputsNow, okPts } = await import("../../src/editor/inputsRust.ts");

type P = { x: number; y: number };
interface Opts { rectRadius: number; polygonSides: number; starTips: number; starInner: number; ringWall: number }
const MM = 2;
const defOpts: Opts = { rectRadius: 0, polygonSides: 6, starTips: 5, starInner: 50, ringWall: 5 };

// drag_rect / from_center in src-ui/drawtools.rs
function dragRect(tool: string, a: P, b: P, shift: boolean, ctrl: boolean) {
  let dx = b.x - a.x, dy = b.y - a.y;
  if (shift) { const m = Math.max(Math.abs(dx), Math.abs(dy)); dx = Math.sign(dx || 1) * m; dy = Math.sign(dy || 1) * m; }
  const center = tool === "ellipse" ? !ctrl : ctrl;
  return center ? { x0: a.x - dx, y0: a.y - dy, x1: a.x + dx, y1: a.y + dy } : { x0: a.x, y0: a.y, x1: a.x + dx, y1: a.y + dy };
}
function angle(c: P, w: P, shift: boolean) {
  const r = Math.hypot(w.x - c.x, w.y - c.y);
  let a = Math.atan2(w.y - c.y, w.x - c.x);
  if (shift) { const step = Math.PI / 12; a = Math.round(a / step) * step; }
  return { r, a };
}
// finish_drag_draw in src-ui/drawtools.rs (after the size check)
function drag(tool: string, o: Opts, s: P, w: P, shift: boolean, ctrl: boolean): any {
  const size = Math.hypot(w.x - s.x, w.y - s.y);
  const poly = (pts: P[]) => T.createPolyline(pts, true, "outside");
  const wide = (r: any) => Math.abs(r.x1 - r.x0) > 0 && Math.abs(r.y1 - r.y0) > 0;
  switch (tool) {
    case "rect": { const r = dragRect(tool, s, w, shift, ctrl); return wide(r) ? [poly(T.makeRectPoints(r.x0, r.y0, r.x1, r.y1, o.rectRadius * MM))] : []; }
    case "circle": return [T.createCircle(s.x, s.y, size)];
    case "ellipse": {
      const r = dragRect(tool, s, w, shift, ctrl);
      const cx = (r.x0 + r.x1) / 2, cy = (r.y0 + r.y1) / 2, rx = Math.abs(r.x1 - r.x0) / 2, ry = Math.abs(r.y1 - r.y0) / 2;
      if (!(rx > 0 && ry > 0)) return [];
      return Math.abs(rx - ry) < 1e-9 ? [T.createCircle(cx, cy, rx)] : [poly(T.makeEllipsePoints(cx, cy, rx, ry))];
    }
    case "polygon": { const { r, a } = angle(s, w, shift); return [poly(T.makePolygonPoints(s.x, s.y, r, o.polygonSides, a))]; }
    case "star": {
      const { r, a } = angle(s, w, shift);
      return [poly(inputsNow({ op: "star", cx: s.x, cy: s.y, r, n: o.starTips, inner: o.starInner / 100, a }, okPts))];
    }
    case "slot": {
      const r = dragRect(tool, s, w, shift, ctrl);
      return wide(r) ? [poly(inputsNow({ op: "slot", ...r }, okPts))] : [];
    }
    case "ring": {
      const inner = inputsNow<number | null>({ op: "ring", outer: size, wall: o.ringWall * MM }, (x: any) => x === null || Number.isFinite(x));
      if (inner === null) return "tooThick";
      const groupId = "grp-" + T.newId();
      const outer = Object.assign(T.createCircle(s.x, s.y, size), { groupId });
      const hole = Object.assign(T.createCircle(s.x, s.y, inner, "inside"), { groupId });
      return [outer, hole];
    }
  }
  throw new Error(tool);
}

interface DragCase { name: string; tool: string; start: P; end: P; shift?: boolean; ctrl?: boolean; opts?: Partial<Opts> }
const drags: DragCase[] = [
  { name: "rect", tool: "rect", start: { x: 20, y: 30 }, end: { x: 140.5, y: -12.25 } },
  { name: "rect-square-center", tool: "rect", start: { x: 100, y: 100 }, end: { x: 130, y: 112 }, shift: true, ctrl: true },
  { name: "rect-radius", tool: "rect", start: { x: 0, y: 0 }, end: { x: 80, y: 50 }, opts: { rectRadius: 3.5 } },
  { name: "circle", tool: "circle", start: { x: 50, y: 60 }, end: { x: 71.3, y: 77.9 } },
  { name: "ellipse-center", tool: "ellipse", start: { x: 200, y: 150 }, end: { x: 260, y: 180 } },
  { name: "ellipse-corner", tool: "ellipse", start: { x: 0, y: 0 }, end: { x: 90, y: 40 }, ctrl: true },
  { name: "ellipse-circle", tool: "ellipse", start: { x: 0, y: 0 }, end: { x: 30, y: 10 }, shift: true },
  { name: "polygon", tool: "polygon", start: { x: 100, y: 80 }, end: { x: 137.2, y: 101.9 } },
  { name: "polygon-8-shift", tool: "polygon", start: { x: 100, y: 80 }, end: { x: 137.2, y: 101.9 }, shift: true, opts: { polygonSides: 8 } },
  { name: "star", tool: "star", start: { x: 300, y: 200 }, end: { x: 260, y: 255 } },
  { name: "star-7-30", tool: "star", start: { x: 300, y: 200 }, end: { x: 343.1, y: 187.7 }, shift: true, opts: { starTips: 7, starInner: 30 } },
  { name: "slot-h", tool: "slot", start: { x: 10, y: 10 }, end: { x: 110, y: 40 } },
  { name: "slot-v-center", tool: "slot", start: { x: 60, y: 60 }, end: { x: 75, y: 130 }, ctrl: true },
  { name: "slot-round", tool: "slot", start: { x: 0, y: 0 }, end: { x: 40, y: 25 }, shift: true },
  { name: "ring", tool: "ring", start: { x: 150, y: 150 }, end: { x: 190, y: 171 } },
  { name: "ring-wall", tool: "ring", start: { x: 150, y: 150 }, end: { x: 190, y: 171 }, opts: { ringWall: 12.25 } },
  { name: "ring-too-thick", tool: "ring", start: { x: 0, y: 0 }, end: { x: 8, y: 0 } },
];
interface ArcCase { name: string; tool: "arc" | "arcCenter"; pts: P[]; shift?: boolean; ctrl?: boolean }
const arcs: ArcCase[] = [
  { name: "arc3", tool: "arc", pts: [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 50, y: 30 }] },
  { name: "arc3-cw", tool: "arc", pts: [{ x: 10, y: 20 }, { x: 80, y: 90 }, { x: 70, y: 25 }] },
  { name: "arcCenter-ccw", tool: "arcCenter", pts: [{ x: 100, y: 100 }, { x: 150, y: 100 }, { x: 90, y: 160 }] },
  { name: "arcCenter-cw", tool: "arcCenter", pts: [{ x: 100, y: 100 }, { x: 150, y: 100 }, { x: 90, y: 160 }], ctrl: true },
  { name: "arcCenter-snap", tool: "arcCenter", pts: [{ x: 0, y: 0 }, { x: 40, y: 10 }, { x: -13, y: 33 }], shift: true },
];

// ids: numbered in order of appearance
function renumber(v: any): any {
  const map = new Map<string, string>();
  const id = (s: string) => { if (!map.has(s)) map.set(s, "id" + (map.size + 1)); return map.get(s)!; };
  const walk = (x: any): any => {
    if (Array.isArray(x)) return x.map(walk);
    if (x && typeof x === "object") {
      const o: any = {};
      for (const [k, val] of Object.entries(x)) o[k] = k === "id" ? id(val as string) : k === "groupId" ? "grp-" + id((val as string).slice(4)) : walk(val);
      return o;
    }
    return x;
  };
  return walk(v);
}

const out: any[] = [];
for (const c of drags) {
  const o = { ...defOpts, ...(c.opts ?? {}) };
  out.push({ ...c, opts: o, kind: "drag", result: renumber(drag(c.tool, o, c.start, c.end, !!c.shift, !!c.ctrl)) });
}
for (const c of arcs) {
  let shape: any;
  const [a, b, p] = c.pts;
  if (c.tool === "arc") shape = T.createArc(a.x, a.y, b.x, b.y, p.x, p.y);
  else {
    const r = inputsNow<any>({ op: "centerArc", c: a, start: b, mouse: p, ccw: !c.ctrl, snapRad: c.shift ? Math.PI / 12 : 0 }, () => true);
    shape = r ? T.createArc(r.start.x, r.start.y, r.end.x, r.end.y, r.mid.x, r.mid.y) : null;
  }
  out.push({ ...c, kind: "arc", result: renumber(shape ? [shape] : []) });
}
const file = fileURLToPath(new URL("./fixtures/drawtools-twins.json", import.meta.url));
writeFileSync(file, JSON.stringify(out, null, 1) + "\n");
console.log(`${out.length} cases → ${file}`);
