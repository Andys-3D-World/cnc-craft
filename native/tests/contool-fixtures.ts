// REFERENCE RESULTS OF THE APP'S CONSTRAINT TOOL for the twin test of the native trial app (native/src/contool.rs).
// The tool lives in src-ui/contool.rs (WebAssembly with a JS host, needs the browser); its steps are written out below
// one to one (find_at, build, add_con, solve_apply_rust, write_back, con_edit, con_delete_selected, con_after_node_move,
// con_after_move, draw_freedom's groups) and run headless with the app's own helpers: makeRectPoints, convertToPolyline,
// updatePolylineBounds, arcGeometry, translateShape (src/shapeTransform.ts), circumcircle/satisfied/freedom/idsOf
// (src/editor/sketchSolve.ts) and typedLen/typedAngle (src/editor/typedValues.ts), all solving with sketchsolve.rs as
// WebAssembly ("sketch_solve", 60 steps – what readInRust runs in the app). Free curves (bez with handles) are not part of
// the cases: their write-back needs syncPoints from src-ui (bezier) – covered by the native unit tests only.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/contool-fixtures.ts
// writes native/tests/fixtures/contool-twins.json; `cd native && cargo test --release contool` compares.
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

const { loadRustNow, rustNow } = await import("../../src/wasm/rustNow.ts");
if (!await loadRustNow(readFileSync(new URL("../../public/wasm/cnc_core.wasm", import.meta.url)))) throw new Error("public/wasm/cnc_core.wasm missing – node scripts/buildWasm.mjs");
const T = await import("../../src/shapeTransform.ts");
const S = await import("../../src/editor/sketchSolve.ts");
const { typedLen, typedAngle } = await import("../../src/editor/typedValues.ts");

type P = { x: number; y: number };
const MM = T.MM_TO_PIXEL;
const SEG_TOL = 10, PT_TOL = 12;   // screenDist(10 / 12) at scale 1

// ------------------------------------------------------------------ src-ui/contool.rs, written out

let shapes: any[] = [];
let log: any[] = [];
const say = (key: string, vars?: Record<string, string>) => log.push(vars ? { key, vars } : { key });

function usableLine(s: any): boolean {
  if (!s || s.textData || s.isText || s.type === "image") return false;
  if (s.type === "rect") return true;
  if (s.type !== "polyline" || !(s.points?.length >= 2) || s.points.length > 2000) return false;
  const differs = (n: any, k: string) => { const q = n[k]; return !!q && (q.x !== n.x || q.y !== n.y); };
  return !(s.bez ?? []).some((n: any) => differs(n, "hi") || differs(n, "ho"));
}
const isCircle = (s: any) => s?.type === "circle" && !s.textData;
const isArc = (s: any) => s?.type === "arc" && !s.textData;
const isCurve = (s: any) => s?.type === "polyline" && !s.textData && Array.isArray(s.bez) && s.bez.length >= 2 && !usableLine(s);
const nsOf = (s: any) => isCircle(s) ? -1 : isArc(s) ? -2 : isCurve(s) ? -(100000 + s.bez.length) : s.points.length;
function vec(s: any): P[] {
  if (isCircle(s)) return [{ x: s.x, y: s.y }, { x: Math.abs(s.w), y: 0 }];
  if (isArc(s)) return [{ x: s.x, y: s.y }, { x: s.x + s.w, y: s.y + s.h }, { x: s.midX, y: s.midY }];
  if (isCurve(s)) return s.bez.map((n: any) => ({ x: n.x, y: n.y }));
  return s.points;
}
function circleOf(s: any): { c: P; r: number } | null {
  if (isCircle(s)) return { c: { x: s.x, y: s.y }, r: Math.abs(s.w) };
  if (isArc(s)) { const v = vec(s); return S.circumcircle(v[0], v[1], v[2]); }
  return null;
}
function writeBack(s: any, pts: P[]) {
  if (isCircle(s)) { s.x = pts[0].x; s.y = pts[0].y; s.w = Math.abs(pts[1].x); s.h = Math.abs(pts[1].x); return; }
  if (isArc(s)) { s.x = pts[0].x; s.y = pts[0].y; s.w = pts[1].x - pts[0].x; s.h = pts[1].y - pts[0].y; s.midX = pts[2].x; s.midY = pts[2].y; return; }
  if (isCurve(s)) throw new Error("curves are not part of the cases");
  s.points = pts;
  if (s.bez && s.bez.length === pts.length) s.bez = pts.map((q, i) => ({ ...s.bez[i], x: q.x, y: q.y }));
  else delete s.bez;
  delete s.tabPts;
  if (s.tabMode === "manual") s.tabMode = "auto";
  T.updatePolylineBounds(s);
}
const byId = () => new Map(shapes.map(s => [s.id, s]));
function alive(con: any, owner: string, map: Map<string, any>): boolean {
  const ids = Object.keys(con.ns ?? {});
  if (!ids.includes(owner)) return false;
  const ok = ids.every(id => {
    const s = map.get(id), n = con.ns[id];
    if (n === -1) return isCircle(s);
    if (n === -2) return isArc(s);
    if (n <= -100000) return isCurve(s) && s.bez.length === -n - 100000;
    return s?.type === "polyline" && !isCurve(s) && s.points.length === n;
  });
  return ok && S.idsOf(con).every((id: string) => ids.includes(id));
}
function allCons() {
  const map = byId(), out: { owner: any; idx: number; c: any }[] = [];
  for (const s of shapes) (s.gcons ?? []).forEach((c: any, idx: number) => { if (alive(c, s.id, map)) out.push({ owner: s, idx, c }); });
  return out;
}
const hasCons = (id: string) => allCons().some(e => e.c.ns && id in e.c.ns);
function prune() {
  const map = byId();
  for (const s of shapes) {
    if (!s.gcons?.length) continue;
    const keep = s.gcons.filter((c: any) => alive(c, s.id, map));
    if (keep.length) s.gcons = keep; else delete s.gcons;
  }
}
function component(ids: string[], extra: any[]) {
  const list = [...allCons().map(e => e.c), ...extra];
  const sh: string[] = [];
  for (const id of ids) if (!sh.includes(id)) sh.push(id);
  const cons = new Set<any>(), order: any[] = [];
  let grew = true;
  while (grew) {
    grew = false;
    for (const c of list) {
      if (cons.has(c)) continue;
      const cid = Object.keys(c.ns);
      if (cid.some(id => sh.includes(id))) {
        cons.add(c); order.push(c);
        for (const id of cid) if (!sh.includes(id)) sh.push(id);
        grew = true;
      }
    }
  }
  return { cons: order, comp: sh };
}
function solveApply(ids: string[], extra: any[], weight: (id: string, i: number) => number): boolean {
  const map = byId();
  const { cons, comp } = component(ids, extra);
  if (!cons.length) return true;
  const sh = new Map<string, P[]>();
  for (const id of comp) sh.set(id, vec(map.get(id)));
  const circ = comp.filter(id => isCircle(map.get(id)));
  const weights: Record<string, number[]> = {};
  for (const id of comp) weights[id] = sh.get(id)!.map((_, i) => weight(id, i) * (i === 1 && circ.includes(id) ? 1e4 : 1));
  const r = rustNow<any>("sketch_solve", { shapes: [...sh], cons, weights });
  if (!r?.ok) return false;
  const now = byId();
  for (const [id, pts] of r.shapes as [string, P[]][]) {
    const before = sh.get(id)!, s = now.get(id);
    if (!s || pts.every((q, i) => q.x === before[i]?.x && q.y === before[i]?.y)) continue;
    writeBack(s, pts);
  }
  return true;
}
function findAt(w: P, types: string[]) {
  let best: any = null;
  const take = (f: any, tol: number, bonus: number) => { if (f.d <= tol && (!best || f.d - bonus < best.d)) { f.d -= bonus; best = f; } };
  const has = (k: string) => types.includes(k);
  for (const s of shapes) {
    const id = s.id;
    if (isCircle(s)) {
      const r = Math.abs(s.w), dc = Math.hypot(w.x - s.x, w.y - s.y);
      if (has("pt")) take({ pick: { t: "pt", ref: { id, i: 0 } }, d: dc, s }, PT_TOL, PT_TOL);
      if (has("cir")) take({ pick: { t: "cir", ref: { id } }, d: Math.abs(dc - r), s }, SEG_TOL, 0);
      continue;
    }
    if (isArc(s)) {
      const v = vec(s), g = T.arcGeometry(s);
      if (has("pt")) for (const i of [0, 1]) take({ pick: { t: "pt", ref: { id, i } }, d: Math.hypot(w.x - v[i].x, w.y - v[i].y), s }, PT_TOL, PT_TOL);
      if (has("cir") && g) take({ pick: { t: "cir", ref: { id, arc: true } }, d: Math.abs(Math.hypot(w.x - g.cx, w.y - g.cy) - g.r), s }, SEG_TOL, 0);
      continue;
    }
    if (isCurve(s) || !usableLine(s)) continue;
    const rect = s.type === "rect";
    const pts: P[] = rect ? T.makeRectPoints(s.x, s.y, s.x + s.w, s.y + s.h) : s.points;
    const closed = rect || !!s.closed, n = pts.length;
    if (has("pt") && !rect) pts.forEach((q, i) => take({ pick: { t: "pt", ref: { id, i } }, d: Math.hypot(w.x - q.x, w.y - q.y), s }, PT_TOL, PT_TOL));
    if (has("seg")) for (let i = 0; i < (closed ? n : n - 1); i++) {
      const a = pts[i], b = pts[(i + 1) % n], dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
      if (l2 < 1e-12) continue;
      const u = Math.max(0, Math.min(1, ((w.x - a.x) * dx + (w.y - a.y) * dy) / l2));
      take({ pick: { t: "seg", ref: { id, i, j: (i + 1) % n } }, d: Math.hypot(w.x - a.x - dx * u, w.y - a.y - dy * u), s }, SEG_TOL, 0);
    }
  }
  return best;
}
function steps(k: string): string[][] {
  switch (k) {
    case "h": case "v": return [["seg"]];
    case "len": return [["seg", "cir"]];
    case "fix": return [["pt"]];
    case "par": case "perp": case "ang": return [["seg"], ["seg"]];
    case "eq": return [["seg", "cir"], ["seg", "cir"]];
    case "coin": return [["pt"], ["pt"]];
    case "on": return [["pt"], ["seg", "cir"]];
    case "tan": return [["seg", "cir"], ["seg", "cir"]];
    default: return [["cir"], ["cir"]];
  }
}
const samePick = (a: any, b: any) => a.t === b.t && a.ref.id === b.ref.id && (a.t === "cir" || a.ref.i === b.ref.i);
const numText = (mm: number, inch: boolean) => String(+((inch ? mm / 25.4 : mm).toFixed(inch ? 4 : 3)));
function angleOf(a: any, b: any, map: Map<string, any>) {
  const pa = map.get(a.id).points, pb = map.get(b.id).points;
  const dx = pa[a.j].x - pa[a.i].x, dy = pa[a.j].y - pa[a.i].y, ex = pb[b.j].x - pb[b.i].x, ey = pb[b.j].y - pb[b.i].y;
  let deg = (Math.atan2(dx * ey - dy * ex, dx * ex + dy * ey) * 180) / Math.PI;
  if (deg < 0) deg += 180;
  return deg;
}
function build(k: string, p: any[], map: Map<string, any>): any {
  const ra = p[0].ref, rb = p[1]?.ref, ta = p[0].t, tb = p[1]?.t, same = ra.id === rb?.id;
  switch (k) {
    case "h": case "v": return { k, a: ra };
    case "par": case "perp": return { k, a: ra, b: rb };
    case "eq": if (ta !== tb) return "con.mixEq"; return ta === "cir" ? { k: "eqR", c: ra, d: rb } : { k: "eq", a: ra, b: rb };
    case "coin": if (same) return "con.samePoint"; return { k: "coin", p: ra, q: rb };
    case "fix": return { k: "fix", p: ra, at: { ...vec(map.get(ra.id))[ra.i] } };
    case "on": if (same) return "con.sameShape"; return tb === "cir" ? { k: "onCirc", p: ra, c: rb } : { k: "onLine", p: ra, a: rb };
    case "tan": {
      if (ta === "seg" && tb === "seg") return "con.tanNeedsCircle";
      if (ta === "cir" && tb === "cir") {
        if (same) return "con.sameShape";
        const k1 = circleOf(map.get(ra.id)), k2 = circleOf(map.get(rb.id));
        if (!k1 || !k2) return "con.pickCircle";
        return { k: "tanC", c: ra, d: rb, inner: Math.hypot(k1.c.x - k2.c.x, k1.c.y - k2.c.y) < Math.max(k1.r, k2.r) };
      }
      const [seg, cir] = ta === "seg" ? [ra, rb] : [rb, ra];
      return { k: "tanL", a: seg, c: cir };
    }
    case "conc": if (same) return "con.sameShape"; return { k: "conc", c: ra, d: rb };
  }
  return "con.pickSeg";
}
const uiKind = (c: any) => ({ eqR: "eq", rad: "len", onLine: "on", onCirc: "on", tanL: "tan", tanC: "tan" } as any)[c.k] ?? c.k;
function addCon(con: any, heavyIds: string[]): boolean {
  prune();
  const map = byId(), ids = S.idsOf(con);
  const ns: any = {};
  for (const id of ids) ns[id] = nsOf(map.get(id));
  const stored = { ...con, ns };
  const heavy = ids.length > 1 ? heavyIds : [];
  if (!solveApply(ids, [stored], id => heavy.includes(id) ? 20 : 1)) { say("con.conflict"); return false; }
  const owner = map.get(ids[0]);
  owner.gcons = [...(owner.gcons ?? []), stored];
  say("con.added", { k: "con.k." + uiKind(con) });
  return true;
}
const stripDia = (s: string) => s.replace(/^[øØ⌀]\s*/, "");
let picks: any[] = [];
let asking: ((txt: string | null) => void) | null = null;
function conClick(kind: string, w: P): any {
  const st = steps(kind), step = st[picks.length];
  const f = findAt(w, step);
  if (!f) { say(step.length === 1 && step[0] === "pt" ? "con.pickPoint" : step.includes("seg") ? "con.pickSeg" : "con.pickCircle"); return { note: true }; }
  if (picks.some(p => samePick(p, f.pick))) return { nothing: true };
  if (f.pick.t !== "cir" && f.s.type === "rect") T.convertToPolyline(f.s);
  picks.push(f.pick);
  if (picks.length < st.length) return { nothing: true };
  const p = picks; picks = [];
  const map = byId(), first = p[0].ref.id;
  if (kind === "len") {
    const r = p[0].ref;
    if (p[0].t === "cir") {
      const d = ((circleOf(map.get(r.id))?.r ?? 0) * 2) / MM;
      asking = txt => { const m = txt === null ? NaN : typedLen(stripDia(txt), false); if (m > 0) addCon({ k: "rad", c: r, v: (m / 2) * MM }, [first]); };
      return { ask: numText(d, false) };
    }
    const pts = map.get(r.id).points;
    const cur = Math.hypot(pts[r.j].x - pts[r.i].x, pts[r.j].y - pts[r.i].y) / MM;
    asking = txt => { const m = txt === null ? NaN : typedLen(txt, false); if (m > 0) addCon({ k: "len", a: r, v: m * MM }, [first]); };
    return { ask: numText(cur, false) };
  }
  if (kind === "ang") {
    const a = p[0].ref, b = p[1].ref;
    asking = txt => { const v = txt === null ? NaN : typedAngle(txt); if (Number.isFinite(v)) addCon({ k: "ang", a, b, v }, [first]); };
    return { ask: String(+angleOf(a, b, map).toFixed(2)) };
  }
  const con = build(kind, p, map);
  if (typeof con === "string") { say(con); return { note: true }; }
  return { done: addCon(con, [first]) };
}
function conEdit(owner: string, idx: number): any {
  const s = byId().get(owner), con = s?.gcons?.[idx];
  if (!con) return { none: true };
  const ids = Object.keys(con.ns), k = con.k;
  if (k === "len" || k === "rad" || k === "ang") {
    const old = con.v;
    const initial = k === "len" ? numText(old / MM, false) : k === "rad" ? numText((old * 2) / MM, false) : String(+old.toFixed(3));
    asking = txt => {
      if (txt === null) return;
      const change = (v: number, msg: () => void) => {
        con.v = v;
        if (!solveApply(ids, [], () => 1)) { con.v = old; say("con.conflict"); } else msg();
      };
      if (k === "ang") { const v = typedAngle(txt); if (Number.isFinite(v)) change(v, () => say("con.angSet", { v: String(+v.toFixed(3)) })); return; }
      const m = typedLen(stripDia(txt), false);
      if (!(m > 0)) return;
      change(k === "rad" ? (m / 2) * MM : m * MM, () => say("con.lenSet", { v: `${m.toFixed(2)} mm` }));
    };
    return { ask: initial };
  }
  const ok = solveApply(ids, [], () => 1);
  say(ok ? "con.restored" : "con.conflict");
  return { done: ok };
}
function conDelete(owner: string, idx: number): boolean {
  const s = byId().get(owner);
  if (!s?.gcons?.[idx]) return false;
  const keep = s.gcons.filter((_: any, i: number) => i !== idx);
  if (keep.length) s.gcons = keep; else delete s.gcons;
  say("con.deleted");
  return true;
}
function afterNodeMove(id: string, idx: number, prev: P[]) {
  if (!hasCons(id)) return;
  if (!solveApply([id], [], (s, i) => s === id && i === idx ? 1e6 : 1)) writeBack(byId().get(id), prev.map(q => ({ ...q })));
}
function afterMove(ids: string[]) {
  const moved: string[] = [];
  for (const id of ids) if (hasCons(id) && !moved.includes(id)) moved.push(id);
  if (!moved.length) return;
  if (!solveApply(moved, [], id => moved.includes(id) ? 1e4 : 1)) say("con.brokenByMove");
}
// draw_freedom's groups and the colour of each glyph (satisfied)
function summary() {
  const list = allCons(), map = byId();
  const parent = new Map<string, string>();
  const find = (a: string) => { while (parent.get(a) !== a) a = parent.get(a)!; return a; };
  for (const e of list) {
    const ids = Object.keys(e.c.ns);
    for (const id of ids) if (!parent.has(id)) parent.set(id, id);
    for (const id of ids.slice(1)) parent.set(find(id), find(ids[0]));
  }
  const groups: { root: string; ids: string[]; cons: any[] }[] = [];
  for (const e of list) {
    const ids = Object.keys(e.c.ns), root = find(ids[0]);
    let g = groups.find(x => x.root === root);
    if (!g) { g = { root, ids: [], cons: [] }; groups.push(g); }
    for (const id of ids) if (!g.ids.includes(id)) g.ids.push(id);
    g.cons.push(e.c);
  }
  const free = groups.map(g => {
    const sh = new Map(g.ids.map(id => [id, vec(map.get(id))]));
    return { ids: g.ids, free: S.freedom(sh, g.cons, new Set(g.ids.filter(id => isCircle(map.get(id))))) };
  });
  const sh = new Map<string, P[]>();
  for (const e of list) for (const id of Object.keys(e.c.ns)) if (!sh.has(id)) sh.set(id, vec(map.get(id)));
  return { free, sat: list.map(e => S.satisfied(e.c, sh, 0.002 * MM)) };
}

// ------------------------------------------------------------------ cases

const line = (id: string, pts: [number, number][], closed = false) => { const s = T.createPolyline(pts.map(([x, y]) => ({ x, y })), closed, "on-line"); s.id = id; return s; };
const circle = (id: string, x: number, y: number, r: number) => { const s = T.createCircle(x, y, r); s.id = id; return s; };
const arc = (id: string, sx: number, sy: number, ex: number, ey: number, mx: number, my: number) => { const s = T.createArc(sx, sy, ex, ey, mx, my); s.id = id; return s; };
const rect = (id: string, x: number, y: number, w: number, h: number) => ({ id, type: "rect", x, y, w, h, rotation: 0, millingMode: "outside", millingDepth: -2 });

type Act = { click: [number, number]; kind: string } | { answer: string | null } | { node: [string, number, number, number] } | { move: [string[], number, number] } | { edit: [string, number] } | { del: [string, number] };
const cases: { name: string; shapes: any[]; acts: Act[] }[] = [
  { name: "h-line", shapes: [line("a", [[0, 0], [100, 10]])], acts: [{ kind: "h", click: [50, 5] }] },
  { name: "v-line-miss", shapes: [line("a", [[0, 0], [10, 100]])], acts: [{ kind: "v", click: [200, 200] }, { kind: "v", click: [5, 50] }] },
  { name: "rect-len", shapes: [rect("r", 10, 20, 40, 20)], acts: [{ kind: "len", click: [30, 20] }, { answer: "30" }, { edit: ["r", 0] }, { answer: "Ø 25" }, { del: ["r", 0] }] },
  { name: "rect-len-cancel", shapes: [rect("r", 10, 20, 40, 20)], acts: [{ kind: "len", click: [30, 20] }, { answer: null }] },
  { name: "par-perp", shapes: [line("a", [[0, 0], [100, 0]]), line("b", [[0, 30], [100, 45]]), line("c", [[120, 0], [150, 60]])], acts: [{ kind: "par", click: [50, 0] }, { kind: "par", click: [50, 37] }, { kind: "perp", click: [50, 0] }, { kind: "perp", click: [135, 30] }] },
  { name: "eq-segs-and-circles", shapes: [line("a", [[0, 0], [100, 0]]), line("b", [[0, 30], [60, 30]]), circle("c1", 200, 0, 10), circle("c2", 260, 0, 25)], acts: [{ kind: "eq", click: [50, 0] }, { kind: "eq", click: [30, 30] }, { kind: "eq", click: [210, 0] }, { kind: "eq", click: [285, 0] }, { kind: "eq", click: [50, 0] }, { kind: "eq", click: [200, 10] }] },
  { name: "coin-move-node", shapes: [line("a", [[0, 0], [100, 0]]), line("b", [[105, 3], [105, 50]])], acts: [{ kind: "coin", click: [100, 0] }, { kind: "coin", click: [100, 0] }, { kind: "coin", click: [105, 3] }, { move: [["a"], 0, 20] }, { node: ["b", 1, 150, 80] }] },
  { name: "coin-same-shape", shapes: [line("a", [[0, 0], [100, 0], [100, 50]])], acts: [{ kind: "coin", click: [0, 0] }, { kind: "coin", click: [100, 50] }] },
  { name: "fix-and-h-node", shapes: [line("a", [[0, 0], [100, 10], [150, 60]])], acts: [{ kind: "fix", click: [0, 0] }, { kind: "h", click: [50, 5] }, { node: ["a", 1, 120, 40] }, { node: ["a", 0, 30, 30] }] },
  { name: "tan-circles", shapes: [circle("c1", 0, 0, 10), circle("c2", 30, 0, 5), circle("c3", 3, 1, 4)], acts: [{ kind: "tan", click: [10, 0] }, { kind: "tan", click: [35, 0] }, { kind: "tan", click: [3, 5] }, { kind: "tan", click: [0, -10] }] },
  { name: "tan-line-circle", shapes: [line("a", [[-50, 20], [50, 25]]), circle("c", 0, 0, 10)], acts: [{ kind: "tan", click: [10, 0] }, { kind: "tan", click: [0, 22] }, { kind: "tan", click: [0, 22] }, { kind: "tan", click: [0, 22] }] },
  { name: "on-line-and-circle", shapes: [line("a", [[0, 0], [100, 0]]), line("b", [[40, 10], [40, 60]]), circle("c", 200, 0, 30), line("d", [[150, 50], [160, 80]])], acts: [{ kind: "on", click: [40, 10] }, { kind: "on", click: [70, 0] }, { kind: "on", click: [150, 50] }, { kind: "on", click: [230, 0] }, { kind: "on", click: [0, 0] }, { kind: "on", click: [50, 0] }] },
  { name: "conc-rad", shapes: [circle("c1", 0, 0, 10), circle("c2", 5, 3, 20)], acts: [{ kind: "conc", click: [10, 0] }, { kind: "conc", click: [25, 3] }, { kind: "len", click: [0, 10] }, { answer: "ø12" }, { edit: ["c1", 1] }, { answer: "8" }] },
  { name: "ang", shapes: [line("a", [[0, 0], [100, 0]]), line("b", [[0, 20], [80, 60]])], acts: [{ kind: "ang", click: [50, 0] }, { kind: "ang", click: [40, 40] }, { answer: "30" }, { edit: ["a", 0] }, { answer: "45°" }] },
  { name: "arc-rad-tan", shapes: [arc("r", 0, 0, 100, 0, 50, 30), line("l", [[0, 60], [100, 70]])], acts: [{ kind: "len", click: [50, 30] }, { answer: "60" }, { kind: "tan", click: [50, 65] }, { kind: "tan", click: [50, 30] }] },
  { name: "conflict-and-restore", shapes: [line("a", [[0, 0], [100, 5]])], acts: [{ kind: "h", click: [50, 2] }, { kind: "v", click: [50, 0] }, { node: ["a", 1, 100, 40] }, { edit: ["a", 0] }] },
];

const out: any[] = [];
for (const c of cases) {
  shapes = structuredClone(c.shapes);
  picks = []; asking = null;
  const steps_: any[] = [];
  for (const a of c.acts) {
    log = [];
    let res: any = {};
    if ("click" in a) res = conClick(a.kind, { x: a.click[0], y: a.click[1] });
    else if ("answer" in a) { const f = asking; asking = null; f?.(a.answer); }
    else if ("edit" in a) res = conEdit(a.edit[0], a.edit[1]);
    else if ("del" in a) res = { done: conDelete(a.del[0], a.del[1]) };
    else if ("move" in a) { for (const id of a.move[0]) T.translateShape(byId().get(id), a.move[1], a.move[2]); afterMove(a.move[0]); }
    else if ("node" in a) {
      const [id, i, x, y] = a.node, s = byId().get(id);
      const prev = vec(s).map(q => ({ ...q }));
      s.points = s.points.map((q: P, k: number) => k === i ? { x, y } : q);
      T.updatePolylineBounds(s);
      afterNodeMove(id, i, prev);
    }
    steps_.push({ act: a, res, log, shapes: structuredClone(shapes), picks: picks.length, ...summary() });
  }
  out.push({ name: c.name, shapes: c.shapes, steps: steps_ });
}
const file = fileURLToPath(new URL("./fixtures/contool-twins.json", import.meta.url));
writeFileSync(file, JSON.stringify(out, null, 1) + "\n");
console.log(`${out.length} cases → ${file}`);
