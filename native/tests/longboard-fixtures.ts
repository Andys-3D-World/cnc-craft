// REFERENCE OF THE LONG BOARD (mill: cut a finished program into sections with pins) for the twin test of the native
// trial app (native/src/longwin.rs). The window lives in src-ui/longh.rs (WebAssembly, needs the browser); here the same
// steps run headless with the app's own modules: the whole program (generateGcodeFull without keep-out zones and
// without re-measuring), the start values (pins, shift, pin tool), the sections (longBoard.ts → Rust), the hints and the
// list, and for every row the program that "Load" takes and the text that "Save" writes (withPost + postedText).
// The steps are those of src-ui/longh.rs (before it, src/ui/longBoardDialog.ts) line for line.
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/longboard-fixtures.ts
// writes native/tests/fixtures/longboard-twins.json; `cd native && cargo test --release long` compares.
// Each case runs in its own node process (app modules read their settings once, when they are loaded).
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

type Act = ["input", string, string] | ["axis", string] | ["tool", string];
interface LbCase extends Case { acts?: Act[] }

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
  { id: "a1", name: "Flat 6 mm", type: "endmill", diameter: 6, shankDia: 6, flutes: 2, stepZ: 2, feedrate: 1500, rpm: 16000, plungeFeed: 400, rampAngle: 3 },
  { id: "a2", name: "Flat 3 mm", type: "endmill", diameter: 3, shankDia: 3.175, flutes: 2, stepZ: 1, feedrate: 900, rpm: 20000, plungeFeed: 200 },
  { id: "d6", name: "Drill 6", type: "drill", diameter: 6, flutes: 2, stepZ: 3, feedrate: 300, rpm: 3000, plungeFeed: 150 },
  { id: "d8", name: "Drill 8", type: "drill", diameter: 8, flutes: 2, feedrate: 250, plungeFeed: null },
]);
const own = { cnc_craft_tool_library: tools, cnc_craft_active_tool_id: "a1" };
// a long board along X (bed 300 × 200): outline, pockets and holes, one shape with a second tool
const longX = [
  poly("o1", rectPts(10, 40, 700, 150), true, "outside", { millingDepth: -6 }),
  circle("h1", 60, 95, 12, "pocket", { millingDepth: -3 }),
  circle("h2", 360, 95, 10, "inside", { millingDepth: -6, toolId: "a2" }),
  poly("p1", rectPts(480, 70, 620, 120), true, "pocket", { millingDepth: -2 }),
];
const longY = [
  poly("o2", rectPts(30, 10, 150, 640), true, "outside", { millingDepth: -5 }),
  circle("h3", 90, 200, 8, "inside", { millingDepth: -5 }),
  poly("l1", [pt(60, 300), pt(120, 520)], false, "on-line", { millingDepth: -1 }),
];

const CASES: LbCase[] = [
  { name: "x-defaults", lang: "en", settings: {}, project: project("mill", 300, 200, longX) },
  { name: "x-own-tools-de", lang: "de", settings: own, project: project("mill", 300, 200, longX) },
  { name: "y-axis-drill", lang: "en", settings: { ...own, cnc_craft_spindle_invert: "1" }, project: project("mill", 200, 300, longY) },
  { name: "x-linuxcnc-table", lang: "en", settings: { ...own, cnc_craft_post: JSON.stringify({ id: "linuxcnc", toolTable: true }) }, project: project("mill", 300, 200, longX) },
  { name: "x-mach3-pause-de", lang: "de", settings: { ...own, cnc_craft_post: JSON.stringify({ id: "mach3", toolTable: false }) }, project: project("mill", 300, 200, longX) },
  { name: "x-mach4-inch", lang: "en", settings: { ...own, cnc_craft_post: JSON.stringify({ id: "mach4", inch: true, toolTable: true }) }, project: project("mill", 300, 200, longX) },
  { name: "x-tc-m6-stored", lang: "en", settings: { ...own, cnc_craft_probe: JSON.stringify({ tcM6: 1, drOn: 1, drMin: 5 }),
    cnc_craft_longboard: JSON.stringify({ overlap: 8, pinD: 8, thick: 12, spoil: 6, tool: "d8" }) }, project: project("mill", 300, 200, longX) },
  { name: "x-edits", lang: "en", settings: own, project: project("mill", 300, 200, longX),
    acts: [["input", "lb-shift", "180"], ["input", "lb-overlap", "3"], ["input", "lb-p1", "20"], ["input", "lb-thick", "100000"], ["tool", "a2"], ["input", "lb-pind", "3"]] },
  { name: "x-errors", lang: "en", settings: own, project: project("mill", 300, 200, longX),
    acts: [["input", "lb-shift", "400"], ["input", "lb-p2", "5"]] },
  { name: "x-pins-hit", lang: "en", settings: own, project: project("mill", 300, 200, longX),
    acts: [["input", "lb-p1", "60"], ["input", "lb-p2", "100"], ["input", "lb-pa", "50"]] },
  { name: "axis-switch", lang: "en", settings: own, project: project("mill", 300, 200, longX), acts: [["axis", "y"]] },
  { name: "short-one-section", lang: "en", settings: {}, project: project("mill", 300, 200, [poly("s1", rectPts(20, 20, 120, 80), true, "outside")]) },
  { name: "with-zone", lang: "en", settings: own, project: project("mill", 300, 200, [...longX,
    poly("z1", rectPts(0, 0, 40, 30), true, "outside", { keepOut: { height: 20, margin: 5 } })]) },
  { name: "wide-board", lang: "en", settings: own, project: project("mill", 300, 100, [poly("w1", rectPts(10, 10, 600, 130), true, "outside")]) },
  { name: "laser-refused", lang: "en", settings: {}, project: project("laser", 300, 200, [poly("q1", rectPts(10, 10, 600, 50), true, "outside")]) },
  { name: "rotary-refused", lang: "de", settings: { cnc_craft_rotary: JSON.stringify({ on: true }) }, project: project("mill", 300, 200, longX) },
  { name: "empty", lang: "en", settings: {}, project: project("mill", 300, 200, []) },
  { name: "only-vbit", lang: "en", settings: { cnc_craft_tool_library: JSON.stringify([{ id: "v1", name: "V 90", type: "vbit", diameter: 6, angle: 90, feedrate: 800, rpm: 18000 }]) },
    project: project("mill", 300, 200, [poly("v1", rectPts(10, 40, 500, 100), true, "outside", { millingDepth: -1 })]) },
];

async function runCase(c: LbCase) {
  const { mode, i18n, withPost } = await setupCase(c);
  const { t, ascii, tMm } = i18n;
  const logs: string[] = [];
  const log = (s: string) => logs.push(s);
  const { state } = await import("../../src/main.ts") as any;
  const { rotary } = await import("../../src/rotary.ts");
  const { twoSidedOn } = await import("../../src/editor/beds.ts");
  const { bedSizeMm } = await import("../../src/editor/editorState.ts");
  const TL = await import("../../src/toolLibrary.ts");
  const { getTools, DEFAULT_PLUNGE, toolForShape, cutDiameter, toolNumber } = TL;
  const { probeSettings } = await import("../../src/probe.ts");
  const { rustOnly } = await import("../../src/wasm/rustNow.ts");
  const { generateGcode, generateGcodeFull } = await import("../../src/cam.ts");
  const { spindleCode } = await import("../../src/spindleDir.ts");
  const { toolChangeGcode } = await import("../../src/toolChange.ts");
  const { postCtx } = await import("../../src/post/postContext.ts");
  const { postedText, postFileName, postExtensions } = await import("../../src/post/postExport.ts");
  const LB = await import("../../src/longBoard.ts");
  const KEY = "cnc_craft_longboard", SAFE_Z = 5.0;
  const done = (extra: Record<string, unknown> = {}) => ({ log: logs, ...extra });

  // open (long_board_open in src-ui/longh.rs)
  if (mode !== "mill") { log(t("deco.onlyMill")); return done(); }
  if (rotary.on || twoSidedOn()) { log(t("long.notHere")); return done(); }
  const noZones = () => (state.shapes as any[]).filter(s => !s.keepOut);
  const dr = probeSettings.drOn;
  probeSettings.drOn = 0;
  const pr = generateGcodeFull(noZones(), { preview: true });
  probeSettings.drOn = dr;
  const whole = await pr, full = whole.gcode;
  if (!full) { log(whole.warnings[0] || t("gcw.noObjects")); return done(); }
  const lines = full.split("\n"), bad = LB.unsupported(lines), bounds = LB.cutBounds(lines);
  if (bad || !bounds) { log(t("long.unsupported", { g: bad || "?" })); return done(); }
  const warnings = whole.warnings.slice(), hadZones = (state.shapes as any[]).some(s => s.keepOut);
  const bed = bedSizeMm(), tools = getTools().filter(x => x.type === "drill" || x.type === "endmill" || x.type === "bullnose");
  if (!tools.length) { log(t("face.noTool")); return done(); }
  let maxR = -Infinity;
  for (const s of state.shapes as any[]) {
    const each = [...rustOnly<any[]>("mill_ops", { ops: s?.ops ?? null }, "mill ops"), s];
    for (const e of each) { const x = toolForShape(e); maxR = Math.max(maxR, x ? cutDiameter(x) / 2 : 1.5); }
  }
  const o: any = { axis: (bounds.x1 - bounds.x0) / bed.w > (bounds.y1 - bounds.y0) / bed.h ? "x" : "y", start: 20, shift: 0, overlap: 5, pinD: 6, p1: 0, p2: 0, pa: 10, thick: 18, spoil: 10, tool: "" };
  const bedLen = () => (o.axis === "x" ? bed.w : bed.h), bedWide = () => (o.axis === "x" ? bed.h : bed.w);
  const autoPos = () => {
    const c0 = o.axis === "x" ? bounds.y0 : bounds.x0, c1 = o.axis === "x" ? bounds.y1 : bounds.x1, off = o.pinD / 2 + maxR + 4;
    o.shift = Math.max(20, Math.floor((bedLen() - o.start - o.overlap - 12) / 5) * 5);
    o.pa = 10;
    o.p1 = +Math.max(o.pinD, c0 - off).toFixed(1); o.p2 = +Math.min(bedWide() - o.pinD, c1 + off).toFixed(1);
  };
  autoPos();
  try { const s = JSON.parse(localStorage.getItem(KEY) || "{}"); for (const k of ["overlap", "pinD", "thick", "spoil"]) if (Number.isFinite(s[k]) && s[k] > 0) o[k] = s[k]; if (tools.some(x => x.id === s.tool)) o.tool = s.tool; } catch { /* Standard */ }
  autoPos();
  const fits = (x: any) => (x.type === "drill" ? Math.abs(x.diameter - o.pinD) <= 0.05 : x.diameter <= o.pinD + 0.01);
  if (!tools.some(x => x.id === o.tool && fits(x))) o.tool = (tools.find(x => x.type === "drill" && fits(x)) || tools.filter(fits).sort((a, b) => b.diameter - a.diameter)[0] || tools[0]).id;
  const pinTool = () => tools.find(x => x.id === o.tool) || tools[0];
  const fields: [string, string, number, number][] = [["lb-shift", "shift", 1, 10000], ["lb-start", "start", 0, 2000], ["lb-overlap", "overlap", 0.5, 50],
    ["lb-pind", "pinD", 1, 30], ["lb-pa", "pa", 0, 10000], ["lb-p1", "p1", -1000, 10000], ["lb-p2", "p2", -1000, 10000], ["lb-thick", "thick", 0.5, 200], ["lb-spoil", "spoil", 1, 60]];
  const keepVals = () => localStorage.setItem(KEY, JSON.stringify({ overlap: o.overlap, pinD: o.pinD, thick: o.thick, spoil: o.spoil, tool: o.tool }));
  // what the user does in the window (input / axis / tool in window_host)
  for (const a of c.acts ?? []) {
    if (a[0] === "input") {
      const f = fields.find(x => x[0] === a[1]);
      if (!f) continue;
      const v = parseFloat(a[2]);
      if (!Number.isFinite(v) || v < f[2] || v > f[3]) continue;
      o[f[1]] = v; keepVals();
    } else if (a[0] === "axis") { o.axis = a[1]; autoPos(); } else { o.tool = a[1]; keepVals(); }
  }

  const long = () => ({ axis: o.axis, bed: bedLen(), start: o.start, shift: o.shift, overlap: o.overlap, pinD: o.pinD,
    pins: [o.p1, o.p2].map((c: number) => (o.axis === "x" ? { x: o.pa, y: c } : { x: c, y: o.pa })) });
  const cm = (k: string, v?: Record<string, string | number>) => `(${ascii(tMm(k, v))})`;
  const toolPrefix = ascii(tMm("gc.tool", { name: "@", d: "0" })).split("@")[0];
  const load = (x: any) => (postCtx.toolTable ? [toolChangeGcode(toolNumber(x), cm("gc.toolLoad", { i: 1, name: x.name, d: x.diameter.toFixed(1) }))] : []);
  const startTool = (x: any) => [...load(x), cm("gc.tool", { name: x.name, d: x.diameter.toFixed(1) }), `${spindleCode("M3")} S${Math.round(x.rpm || 12000)} ${cm("gc.spindleOn", { rpm: Math.round(x.rpm || 12000) })}`, `G4 P3 ${cm("gc.spinUp")}`];
  const head = (title: string) => [`(${ascii(title)})`, `G21 ${cm("gc.unitMm")}`, `G90 ${cm("gc.absolute")}`, "G17", `G0 Z${SAFE_Z.toFixed(3)} ${cm("gc.safeZ")}`];
  const foot = () => [`M5 ${cm("gc.spindleOff")}`, `G0 X0 Y0 ${cm("gc.park")}`, `M30 ${cm("gc.end")}`];
  const holes = (shift: number) => long().pins.map(p => (o.axis === "x" ? { x: p.x + shift, y: p.y } : { x: p.x, y: p.y + shift }));
  const holeTool = () => { const x = pinTool(); return { drill: x.type === "drill", diameter: x.diameter, feed: x.feedrate || 800, plunge: x.plungeFeed ?? DEFAULT_PLUNGE, stepZ: x.stepZ || 1 }; };
  const drillPins = (at: { x: number; y: number }[], depth: number): string[] => LB.holeLines(at, o.pinD, depth, holeTool() as any, SAFE_Z);
  const wholeNow = (): string | null => { const d = probeSettings.drOn; probeSettings.drOn = 0; try { return generateGcode(noZones()); } finally { probeSettings.drOn = d; } };

  // the sections (refresh → long_board in Rust, same as checkLong/sections/splitProgram/pinHits)
  const L = long(), min = o.axis === "x" ? bounds.x0 : bounds.y0, max = o.axis === "x" ? bounds.x1 : bounds.y1;
  const keep = o.pinD / 2 + maxR + 1, hl = holes(o.shift);
  const errs = LB.checkLong(L as any, min, max) as string[];
  const secs = errs.includes("shift") ? [] : LB.sections(L as any, max);
  const parts = secs.map(sec => LB.splitProgram(lines, L.axis as any, sec, SAFE_Z, toolPrefix));
  const hits = parts.map(p => ({ pins: LB.pinHits(p.trace, L.pins, keep), holes: LB.pinHits(p.trace, hl, keep) }));

  const spoilProgram = () => [...head(tMm("long.gcSpoil")), ...startTool(pinTool()), ...drillPins(long().pins, o.spoil), ...foot()].join("\n") + "\n";
  const part = (k: number) => (postCtx.foreign ? LB.splitProgram((wholeNow() || "").split("\n"), o.axis, secs[k], SAFE_Z, toolPrefix, postCtx.toolTable) : parts[k]);
  const program = (k: number): string => {
    const p = part(k), last = k === secs.length - 1;
    const out = head(tMm("long.gcHead", { k: k + 1, n: secs.length, s: o.shift }));
    if (!last) {
      out.push(cm("long.gcHoles"), ...startTool(pinTool()), ...drillPins(holes(o.shift), o.thick + 0.5));
      if (p.cuts && !p.firstTool.startsWith(ascii(tMm("gc.tool", { name: pinTool().name, d: pinTool().diameter.toFixed(1) })))) {
        out.push(`M5 ${cm("gc.spindleOff")}`);
        if (!postCtx.toolTable) {
          const next = p.firstTool.slice(toolPrefix.length).trim(), cut = next.lastIndexOf(", "), name = cut > 0 ? next.slice(0, cut) : next, d = /[\d.]+/.exec(next.slice(cut))?.[0] ?? "";
          const nt = getTools().find(x => ascii(x.name).trim() === name);
          out.push(toolChangeGcode(nt ? toolNumber(nt) : 0, cm("gc.toolChange", { i: 2, name, d })));
        }
      }
    }
    const body = p.lines.slice(), on = body.findIndex(l => /^M0?[34]\b/.test(l.trim()));
    if (on >= 0 && !/^G0?4\b/.test((body[on + 1] || "").trim())) body.splice(on + 1, 0, `G4 P3 ${cm("gc.spinUp")}`);
    return [...out, ...body, ...foot()].join("\n") + "\n";
  };

  // shown(): hints and list
  const warn: string[] = [];
  const cross = o.axis === "x" ? [bounds.y0, bounds.y1] : [bounds.x0, bounds.x1];
  const wide = cross[0] < -1e-6 || cross[1] > bedWide() + 1e-6, pinWide = [o.p1, o.p2].some((v: number) => v - o.pinD / 2 < 0 || v + o.pinD / 2 > bedWide());
  if (wide) warn.push(t("long.warnWide", { w: bedWide() }));
  if (pinWide) warn.push(t("long.err.pinOut", { b: bedWide() }));
  for (const e of errs) warn.push(t("long.err." + e, { b: bedLen() }));
  if (!fits(pinTool())) warn.push(t("long.err.tool"));
  let hard = errs.length > 0 || wide || pinWide || !fits(pinTool());
  hits.forEach((h, k) => {
    if (k > 0 && h.pins.length) { hard = true; warn.push(t("long.hitPin", { k: k + 1 })); }
    if (k < parts.length - 1 && h.holes.length) { hard = true; warn.push(t("long.hitHole", { k: k + 1 })); }
  });
  if (secs.length === 1 && !errs.length) warn.push(t("long.fitsAnyway"));
  if (hadZones) warn.push(t("long.zones"));
  warn.push(...warnings.slice(0, 4));
  const okAll = !hard;
  const rows: Record<string, unknown>[] = [];
  const row = async (label: string, info: string, make: () => string, file: string, ok: boolean) => {
    const plain = make();
    const saveLog: string[] = [];
    const text = await postedText(withPost(make), s => saveLog.push(s));
    rows.push({ label, info, ok, file, plain, ...(text !== plain ? { saved: text } : {}), saveLog, saveName: postFileName(file) });
  };
  if (secs.length > 1) await row(t("long.rowSpoil"), t("long.rowSpoilInfo"), spoilProgram, "spoilboard-pins.gcode", okAll);
  for (let k = 0; k < secs.length; k++) {
    const s = secs[k], p = parts[k], tool1 = k < secs.length - 1 ? pinTool().name : p.firstTool.slice(toolPrefix.length).replace(/,.*$/, "");
    await row(t("long.row", { k: s.n, n: secs.length }), p.cuts || k < secs.length - 1 ? t("long.rowInfo", { tool: tool1, e: p.entries }) : t("long.rowEmpty"), () => program(k), `section-${s.n}.gcode`, okAll && (p.cuts > 0 || k < secs.length - 1));
  }
  return done({
    o, maxR, bounds, okAll, warn: warn.map(x => "⚠ " + x).join("\n"), rows, exts: postExtensions(),
    tools: tools.map(x => ({ id: x.id, label: `${x.name} · Ø${x.diameter}`, sel: x.id === o.tool, off: !fits(x) })),
    secs: secs.map(s => ({ n: s.n, lo: Number.isFinite(s.lo) ? s.lo : null, hi: Number.isFinite(s.hi) ? s.hi : null, shift: s.shift })),
    stored: localStorage.getItem(KEY),
  });
}

const main = !!process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
const at = process.argv.indexOf("--case");
if (at >= 0) {
  const c = CASES[Number(process.argv[at + 1])];
  process.stdout.write("\u0001" + JSON.stringify(await runCase(c)));
} else if (main) {
  const out = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${c.name}: ${res.rows ? res.rows.length + " rows" : res.log.join(" / ")}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/longboard-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
