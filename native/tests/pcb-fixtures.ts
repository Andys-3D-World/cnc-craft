// REFERENCE OF THE CIRCUIT BOARD WINDOW for the twin test of the native trial app (native/src/pcbcore.rs).
// The window of the app is src-ui/pcbh.rs (WebAssembly with a DOM); its calculations are the app's own modules, used here
// in node exactly as pcbh.rs calls them through its host (src/ui/pcbDialog.ts): readPcbFile, boardOf, bySize,
// pickHoleTool, cutWidth, gerberBox, isolate, buildDescs. The few lines of pcbh.rs between them (join the copper
// objects of the milled side, box of board and copper, job for isolate, shapes from the descriptions with
// createCircle / createPolyline, depth toFixed(3), groups and tabs) are written out below in the same order.
// The G-code of the inserted shapes is the app's own (cam.generateGcodeFull with the post-processor, as gcode-fixtures.ts).
// Ids come from a fixed random sequence, so the file is the same each run.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/pcb-fixtures.ts
// writes native/tests/fixtures/pcb-twins.json; `cd native && cargo test --release pcb` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface PCase extends Case {
  files: [string, string][];
  /** role overrides (index → role) */
  roles?: Record<number, string>;
  opts: Record<string, unknown>;
  /** hole tool overrides (Ø key → tool id or "") */
  holes?: Record<string, string>;
}

const tools = JSON.stringify([
  { id: "v30", name: "V 30°", type: "vbit", diameter: 3.175, angle: 30, tipDia: 0.1, flutes: 1, stepZ: 0.1, feedrate: 300, rpm: 20000, plungeFeed: 100 },
  { id: "e08", name: "Flat 0.8", type: "endmill", diameter: 0.8, shankDia: 3.175, flutes: 2, stepZ: 0.2, feedrate: 250, rpm: 22000, plungeFeed: 80 },
  { id: "e10", name: "Flat 1.0", type: "endmill", diameter: 1, shankDia: 3.175, flutes: 2, stepZ: 0.3, feedrate: 300, rpm: 22000, plungeFeed: 80 },
  { id: "e20", name: "Flat 2.0", type: "endmill", diameter: 2, shankDia: 3.175, flutes: 2, stepZ: 0.5, feedrate: 400, rpm: 20000, plungeFeed: 100 },
  { id: "d08", name: "Drill 0.8", type: "drill", diameter: 0.8, shankDia: 3.175, flutes: 2, angle: 130, stepZ: 0.5, feedrate: 120, rpm: 20000, plungeFeed: 120 },
  { id: "d10", name: "Drill 1.0", type: "drill", diameter: 1, shankDia: 3.175, flutes: 2, angle: 130, stepZ: 0.5, feedrate: 120, rpm: 20000, plungeFeed: 120 },
]);
const settings = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "e20" };
const project = { format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes: [], machineMode: "mill" };

const head = (fn: string) => `%FSLAX46Y46*%\n%MOMM*%\n%TF.FileFunction,${fn}*%\n`;
const top = head("Copper,L1,Top") + [
  "%ADD10C,0.300000*%", "%ADD11C,1.600000*%", "%ADD12R,1.800000X1.200000*%", "%ADD13O,2.000000X1.000000*%",
  "D11*", "X5000000Y5000000D03*", "X15000000Y5000000D03*",
  "D12*", "X5000000Y15000000D03*", "X15000000Y15000000D03*",
  "D13*", "X10000000Y10000000D03*",
  "D10*", "X5000000Y5000000D02*", "X5000000Y15000000D01*", "X15000000Y5000000D02*", "X12000000Y8000000D01*", "X15000000Y15000000D01*",
  "G36*", "X8000000Y2000000D02*", "X12000000Y2000000D01*", "X12000000Y3500000D01*", "X8000000Y3500000D01*", "X8000000Y2000000D01*", "G37*",
  "M02*",
].join("\n") + "\n";
const bottom = head("Copper,L2,Bot") + [
  "%ADD10C,0.400000*%", "%ADD11C,1.800000*%",
  "D11*", "X4000000Y4000000D03*", "X16000000Y16000000D03*", "X16000000Y4000000D03*",
  "D10*", "X4000000Y4000000D02*", "X16000000Y16000000D01*",
  "G75*", "X16000000Y4000000D02*", "G03X12000000Y8000000I-4000000J0D01*",
  "M02*",
].join("\n") + "\n";
const outline = head("Profile,NP") + ["%ADD10C,0.100000*%", "D10*", "X0Y0D02*", "X20000000Y0D01*", "X20000000Y20000000D01*", "X0Y20000000D01*", "X0Y0D01*", "M02*"].join("\n") + "\n";
const drill = ["M48", "; #@! TF.FileFunction,Plated,1,2,PTH", "METRIC", "T1C0.800", "T2C1.000", "T3C1.200", "%", "G90", "G05", "T1", "X5.0Y5.0", "X15.0Y5.0",
  "T2", "X5.0Y15.0", "X15.0Y15.0", "T3", "X2.0Y10.0G85X4.0Y10.0", "T0", "M30"].join("\n") + "\n";

const base = { side: "top", x: 10, y: 10, thick: 1.6, isoOn: true, isoTool: "v30", isoDepth: 0.1, passes: 2, overlap: 40, drillOn: true, drillMore: 0.3,
  outOn: true, outTool: "e20", outMore: 0.2, tabs: true };
const CASES: PCase[] = [
  { name: "top-vbit-drill-outline", lang: "en", settings, project, files: [["board-F_Cu.gtl", top], ["board-Edge_Cuts.gm1", outline], ["board.drl", drill]], opts: base },
  { name: "bottom-endmill-mirrored", lang: "de", settings, project, files: [["board-F_Cu.gtl", top], ["board-B_Cu.gbl", bottom], ["board-Edge_Cuts.gm1", outline], ["board.drl", drill]],
    opts: { ...base, side: "bottom", x: 40, y: 25, isoTool: "e08", passes: 1, overlap: 0, tabs: false, drillMore: 0.5, outTool: "e10" }, holes: { "1.2": "" } },
  { name: "no-outline-file-holes-milled", lang: "fr", settings, project, files: [["copper.gbr", top], ["holes.xln", drill]], roles: { 0: "top" },
    opts: { ...base, isoDepth: 0.15, passes: 3, overlap: 25, outOn: true }, holes: { "0.8": "e08", "1": "e10" } },
];

// a fixed "random" sequence for newId(): the same ids each run
let seed = 20261213;
Math.random = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };

async function runCase(c: PCase) {
  const { withPost, cam, TL, i18n } = await setupCase(c);
  const { readPcbFile, boardOf, buildDescs, holeMode, pickHoleTool } = await import("../../src/pcb/pcbJob.ts");
  const { bySize } = await import("../../src/pcb/excellon.ts");
  const { gerberBox } = await import("../../src/pcb/gerber.ts");
  const { cutWidth, isolate } = await import("../../src/pcb/field.ts");
  const ST = await import("../../src/shapeTransform.ts");
  void holeMode; void i18n;
  const files: any[] = [];
  for (const [name, text] of c.files) { const f = await readPcbFile(name, text); if (f) files.push(f); }
  for (const [i, r] of Object.entries(c.roles ?? {})) files[Number(i)].role = r;
  const o: any = { ...c.opts };
  const tl = TL.getTools();
  const tool = (id: unknown) => tl.find((x: any) => x.id === id) ?? null;
  // compute (pcbh.rs): board, hole tools, isolation
  const board: any = boardOf(files);
  const key = (d: number) => Math.round(d * 100) / 100;
  const holeTool = new Map<number, string>();
  const sizes = bySize([...board.holes, ...board.slots.map((s: any) => ({ x: 0, y: 0, d: s.d }))]);
  for (const s of sizes) {
    const p: any = pickHoleTool(s.d, tl);
    holeTool.set(s.d, p?.id ?? (s.d <= 3.2 ? "new" : ""));
  }
  for (const [d, id] of Object.entries(c.holes ?? {})) holeTool.set(Number(d), id);
  const it: any = tool(o.isoTool);
  const objs = files.filter(f => f.role === o.side && f.gerber).flatMap(f => f.gerber.objs);
  const w = it ? cutWidth(it, o.isoDepth) : 0;
  let iso: any = null;
  if (o.isoOn && it && objs.length && board && w > 0.01) {
    const cb: any = gerberBox(objs);
    const b = board.box;
    const box = { x0: Math.min(b.x0, cb.x0), y0: Math.min(b.y0, cb.y0), x1: Math.max(b.x1, cb.x1), y1: Math.max(b.y1, cb.y1) };
    iso = isolate({ objs, box, width: w, passes: o.passes, overlap: o.overlap / 100 });
  }
  // ok (pcbh.rs)
  const holeFor = (d: number) => { const id = holeTool.get(key(d)) || ""; return tl.find((x: any) => x.id === id) ?? null; };
  const ot: any = tool(o.outTool);
  const built: any = buildDescs(board, {
    at: { x: o.x, y: o.y }, mirror: o.side === "bottom",
    iso: o.isoOn && iso && it ? { lines: iso.lines, toolId: it.id, depth: o.isoDepth } : null,
    drill: o.drillOn ? { tool: holeFor, depth: o.thick + o.drillMore } : null,
    outline: o.outOn && ot ? { tool: ot, depth: o.thick + o.outMore, tabs: o.tabs } : null,
  });
  const gi = "pcb-" + ST.newId(), gh = "pcb-" + ST.newId(), go = "pcb-" + ST.newId();
  const group: Record<string, string> = { iso: gi, hole: gh, slot: gh, outline: go };
  const shapes = built.descs.map((d: any) => {
    const px = d.pts.map((p: any) => ({ x: p.x * ST.MM_TO_PIXEL, y: p.y * ST.MM_TO_PIXEL }));
    const s = d.type === "circle" ? ST.createCircle(px[0].x, px[0].y, d.r * ST.MM_TO_PIXEL, d.mode) : ST.createPolyline(px, d.closed, d.mode);
    s.millingDepth = Number(d.depth.toFixed(3));
    s.toolId = d.toolId;
    s.groupId = group[d.kind];
    if (d.tabs) { s.tabN = 4; s.tabLen = 3; s.tabH = Math.min(0.8, o.thick / 2); }
    return JSON.parse(JSON.stringify(s));
  });
  (await import("../../src/main.ts") as any).state.shapes = shapes;
  const made = await withPost(() => cam.generateGcodeFull(shapes));
  return {
    roles: files.map(f => f.role), board: { box: board.box, loops: board.loops.length, open: board.open, holes: board.holes.length, slots: board.slots.length },
    holeTool: [...holeTool.entries()], width: w, iso: iso ? { lines: iso.lines.length, nets: iso.nets, bridges: iso.bridges.length, h: iso.h } : null,
    skipped: built.skipped, shapes, gcode: made.gcode, warnings: made.warnings,
  };
}

const main = !!process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
const at = process.argv.indexOf("--case");
if (!main) { /* imported */ } else if (at >= 0) {
  process.stdout.write("\u0001" + JSON.stringify(await runCase(CASES[Number(process.argv[at + 1])])));
} else {
  const out = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${c.name}: ${res.shapes.length} shapes, ${res.gcode ? res.gcode.split("\n").length + " lines" : "no G-code"}, iso ${JSON.stringify(res.iso)}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/pcb-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
