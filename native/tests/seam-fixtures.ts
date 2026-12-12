// REFERENCE OF "SPLIT A BIG PART INTO PIECES" (seam split) for the twin test of the native trial app (native/src/seamwin.rs).
// The window lives in src-ui/splitpw.rs and src-ui/splitjob.rs (WebAssembly, needs the browser); the steps that live in
// TypeScript run here headless with the app's own modules: the job for Rust (splitJobForRust, with the cutting radius of
// src-ui/splitjob.rs radius_of, or the laser/plasma values of splitBeamRust.ts), the first split that fits the bed
// (fitGrid with the remembered seam settings), the result (splitDrawing), the pieces as shapes (piecesFromSummary), moved
// to the bed corner (placeAtCorner), the tool fingerprint (tool_info in splitjob.rs) and the fingerprint of the drawing
// (splitFingerprint). New ids are random in the app: they are numbered in order of appearance here and in the test.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/seam-fixtures.ts
// writes native/tests/fixtures/seam-twins.json; `cd native && cargo test --release seam` compares.
// Each case runs in its own node process (app modules read their settings once, when they are loaded).
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface SeamCase extends Case { grid?: [number, number] }

const P = 2;
const pt = (x: number, y: number) => ({ x: x * P, y: y * P });
const rectPts = (x0: number, y0: number, x1: number, y1: number) => [pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)];
const poly = (id: string, pts: { x: number; y: number }[], closed: boolean, mode: string, extra: Record<string, unknown> = {}) => {
  const xs = pts.map(p => p.x), ys = pts.map(p => p.y);
  const x = Math.min(...xs), y = Math.min(...ys);
  return { id, type: "polyline", points: pts, closed, x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y, rotation: 0, millingMode: mode, millingDepth: -2, ...extra };
};
const circle = (id: string, cx: number, cy: number, r: number, mode: string, extra: Record<string, unknown> = {}) =>
  ({ id, type: "circle", x: cx * P, y: cy * P, w: r * P, h: r * P, rotation: 0, millingMode: mode, millingDepth: -2, ...extra });
const project = (mode: string, w: number, h: number, shapes: unknown[], extra: Record<string, unknown> = {}) =>
  ({ format: "cnc-craft-project", version: 1, bed: { w, h }, shapes, machineMode: mode, ...extra });

const tools = JSON.stringify([
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400 },
  { id: "a2", name: "Flat 3 mm", type: "endmill", diameter: 3, shankDia: 3.175, flutes: 2, stepZ: 1, feedrate: 900, rpm: 20000, plungeFeed: 200, wearOffset: 0.1 },
  { id: "v1", name: "V 60", type: "vbit", diameter: 8, angle: 60, tipDia: 0.2, flutes: 1, stepZ: 1, feedrate: 800, rpm: 18000 },
]);
const own = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a2" };

const board = [
  poly("o1", rectPts(10, 20, 500, 150), true, "outside", { millingDepth: -6, ops: [{ kind: "chamfer", toolId: "v1", depth: -1, chamferW: 1 }] }),
  circle("h1", 260, 85, 20, "pocket", { millingDepth: -3 }),
  circle("d1", 150, 60, 3, "drill", { millingDepth: -6 }),
  poly("l1", [pt(40, 40), pt(470, 130)], false, "on-line", { millingDepth: -1, toolId: "v1" }),
  poly("f1", [pt(60, 120), pt(200, 120)], false, "on-line", { millingDepth: -2, flute: true, fluteIn: 10, fluteEase: "linear" }),
  poly("z1", rectPts(0, 0, 30, 15), true, "outside", { keepOut: { height: 20, margin: 5 } }),
];
const big = [
  poly("o2", rectPts(0, 0, 520, 360), true, "outside", { millingDepth: -8, toolId: "a1" }),
  poly("p2", rectPts(200, 150, 330, 220), true, "pocket", { millingDepth: -2 }),
  circle("c2", 100, 280, 30, "inside", { millingDepth: -8, groupId: "g1" }),
  circle("c3", 100, 280, 10, "engrave", { millingDepth: -1, groupId: "g1" }),
  { id: "t1", type: "text", text: "AB", x: 300, y: 500, w: 60, h: 30, fontSize: 20, rotation: 0, millingMode: "on-line", millingDepth: -0.5 },
];
const stored = { id: "sp1", seams: [{ axis: "x", pos: 255, joint: "puzzle", size: 20, depth: 12, count: 2, spacing: 100, clearance: 0.15, alternate: false }], made: "old" };
const laserShapes = [
  poly("q1", rectPts(10, 10, 420, 120), true, "outside"),
  poly("q2", rectPts(100, 40, 300, 90), true, "fill", { laserLayerId: "L1" }),
  poly("q3", [pt(30, 30), pt(400, 100)], false, "on-line"),
];

const CASES: SeamCase[] = [
  { name: "mill-board", lang: "en", settings: {}, project: project("mill", 300, 200, board) },
  { name: "mill-grid-own-de", lang: "de", settings: { ...own, cnc_craft_seam: JSON.stringify({ joint: "finger", size: 20, depth: 10, count: 3, clearance: 0.2 }) },
    project: project("mill", 300, 200, big), grid: [3, 2] },
  { name: "mill-stored", lang: "en", settings: own, project: project("mill", 300, 200, board.slice(0, 3), { beds: [{ name: "Long", n: 3, mode: "mill", split: stored }], activeBed: 0 }) },
  { name: "mill-butt-y", lang: "en", settings: { cnc_craft_seam: JSON.stringify({ joint: "butt" }) },
    project: project("mill", 200, 300, [poly("o3", rectPts(20, 10, 160, 500), true, "outside", { millingDepth: -4 })]) },
  { name: "mill-no-outline", lang: "en", settings: {}, project: project("mill", 300, 200, [poly("n1", [pt(0, 0), pt(500, 0)], false, "on-line")]) },
  { name: "laser", lang: "en", settings: {}, project: project("laser", 300, 200, laserShapes) },
  { name: "plasma", lang: "fr", settings: {}, project: project("plasma", 300, 200, [poly("r1", rectPts(10, 10, 450, 150), true, "outside"), circle("r2", 220, 80, 15, "inside")]) },
];

/** ids in order of appearance: "#1", "#2" …; group ids "g#1" … */
function numberIds(pieces: any[], ids: Map<string, string>, groups: Map<string, string>) {
  for (const p of pieces) for (const s of p.shapes) {
    if (!ids.has(s.id)) ids.set(s.id, "#" + (ids.size + 1));
    s.id = ids.get(s.id);
    if (typeof s.groupId === "string") {
      if (!groups.has(s.groupId)) groups.set(s.groupId, "g#" + (groups.size + 1));
      s.groupId = groups.get(s.groupId);
    }
  }
}

async function runCase(c: SeamCase) {
  const { shapes, mode, i18n, TL } = await setupCase(c);
  const S = await import("../../src/seamSplit.ts");
  const B = await import("../../src/splitBeamRust.ts");
  const { bedSizeMm } = await import("../../src/editor/editorState.ts");
  const kind: any = mode === "lathe" ? "mill" : mode === "plotter" ? "laser" : mode;
  const bed = bedSizeMm();
  // radius_of in src-ui/splitjob.rs
  const radiusOf = (v: any) => {
    const tl: any = TL.getTool(v.toolId) || TL.activeTool || TL.getTools()[0];
    if (!tl) return 1.5;
    const r = TL.cutDiameter(tl) / 2;
    const angle = Number(tl.angle);
    if (v.mode === "on-line" && TL.CONE_TYPES.includes(tl.type) && angle > 0 && angle < 180)
      return Math.min(r, (tl.tipDia ? Number(tl.tipDia) : 0) / 2 + Math.abs(Number(v.depth)) * Math.tan(angle / 2 * Math.PI / 180));
    return r;
  };
  const options = (setup: any): any => kind === "mill" ? { bed, radiusOf, fallbackDepth: -2 } : B.beamSplitOptions(kind, shapes, setup, bed);
  // tool_info in src-ui/splitjob.rs
  const toolInfo = (setup: any) => kind !== "mill" ? B.beamsNow(kind, shapes, setup).fingerprint
    : TL.getTools().map(t => `${t.id}:${TL.cutDiameter(t)}`).join(",") + "|" + (TL.activeTool?.id ?? "");
  // template() in src-ui/splitpw.rs: the remembered settings of this machine type
  const key = kind === "laser" ? "cnc_craft_seam_laser" : kind === "plasma" ? "cnc_craft_seam_plasma" : "cnc_craft_seam";
  const d = S.defaultSeam("x", 0, kind);
  let extra: any = null;
  try { extra = JSON.parse(localStorage.getItem(key) || "null"); } catch { /* none */ }
  const template = S.cleanSeam({ ...d, ...(extra && typeof extra === "object" ? extra : {}), axis: "x", pos: 0 }) ?? d;
  const data: any = c.project;
  const raw = Array.isArray(data.beds) ? data.beds[data.activeBed ?? 0]?.split : null;
  const storedSplit = raw ? S.cleanSplit(raw) : null;
  const setup: any = storedSplit ? S.cloneSplit(storedSplit) : { id: "new", seams: [] };
  let r = S.splitDrawing(shapes, setup, options(setup));
  const first = { bounds: r.bounds, issues: r.issues };
  let fit: any = null;
  if (r.bounds && !storedSplit) {
    fit = S.fitGrid(shapes, template, options(setup));
    if (fit) setup.seams = fit.seams;
  }
  let even: any = null;
  if (c.grid && r.bounds) {
    even = S.gridSeams(r.bounds, c.grid[0], c.grid[1], setup.seams[0] ?? template);
    if (even) setup.seams = even;
  }
  const job = S.splitJobForRust(shapes, setup, options(setup));
  r = S.splitDrawing(shapes, setup, options(setup));
  const ids = new Map<string, string>(), groups = new Map<string, string>();
  const result = {
    cols: r.cols, rows: r.rows, ok: r.ok, toolDia: r.toolDia, kind: r.kind, kerfShift: r.kerfShift, bounds: r.bounds, issues: r.issues,
    pieces: r.pieces.map(p => ({ name: p.name, col: p.col, row: p.row, fits: p.fits, extent: p.extent })),
    seams: r.seams.map(l => ({ index: l.index, line: l.line, rho: l.profile.rho })),
  };
  // makePieces up to applyPieces (splitjob.rs make_pieces): to the bed corner, the fingerprint of the drawing
  for (const p of r.pieces) S.placeAtCorner(p, bed);
  const pieces = JSON.parse(JSON.stringify(r.pieces.map(p => ({ name: p.name, shapes: p.shapes }))));
  numberIds(pieces, ids, groups);
  const info = toolInfo(setup);
  return {
    template, first, fit, even, setup: JSON.parse(JSON.stringify(setup)), job, result, pieces, toolInfo: info,
    fingerprint: S.splitFingerprint(shapes, setup, info),
    beamJob: kind === "mill" ? null : B.beamJob(kind, shapes, setup),
    lang: i18n.currentLanguage(),
  };
}

const main = !!process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
const at = process.argv.indexOf("--case");
if (at >= 0) {
  const c = CASES[Number(process.argv[at + 1])];
  // ids of new shapes come from Math.random: the same each run
  let seed = 7;
  Math.random = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
  process.stdout.write("\u0001" + JSON.stringify(await runCase(c)));
} else if (main) {
  const out = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${c.name}: ${res.result.pieces.length} pieces, ok ${res.result.ok}, ${res.result.issues.length} issues, fit ${res.fit ? res.fit.cols + "×" + res.fit.rows : "-"}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/seam-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
