// REFERENCE OF "PLACE TABS WITH THE MOUSE" for the twin test of the native trial app (native/src/tabtool.rs).
// The tool lives in src-ui/drawtools.rs (place_tab, Leptos); it uses the app's own src/tabs.ts (outline, outlineFraction,
// cumulative, autoFractions). The click handler is written out below with those helpers (same order of the fields), for a
// fixed zoom (`near` = screenDist(8) in world pixels). The shape under the mouse is given by id (hit-testing is not part
// of the twin). Then the G-code (generateGcodeFull) and the shapes are recorded.
//
//   node native/tests/tabtool-fixtures.ts   → native/tests/fixtures/tabtool-twins.json; `cd native && cargo test --release tabtool`
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface TabCase extends Case { clicks: { id: string; x: number; y: number }[]; near: number; tabW: string; tabH: string }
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
const project = (mode: string, shapes: unknown[]) => ({ format: "cnc-craft-project", version: 1, bed: { w: 300, h: 200 }, shapes, machineMode: mode });

const CASES: TabCase[] = [
  { name: "tabs-mill-rect-circle", lang: "en", settings: {}, near: 4, tabW: "6", tabH: "2",
    project: project("mill", [poly("r1", rectPts(20, 20, 90, 70), true, "outside", { millingDepth: -6, tabN: 4 }), circle("c1", 150, 50, 25, "outside", { millingDepth: -6 })]),
    clicks: [{ id: "r1", x: 2 * 55, y: 2 * 20.5 }, { id: "r1", x: 2 * 20, y: 2 * 45 }, { id: "r1", x: 2 * 90, y: 2 * 30 }, { id: "c1", x: 2 * 175, y: 2 * 50 }, { id: "c1", x: 2 * 150, y: 2 * 75 }, { id: "c1", x: 2 * 175.5, y: 2 * 51 }] },
  { name: "tabs-laser-manual", lang: "de", settings: {}, near: 16, tabW: "x", tabH: "",
    project: project("laser", [poly("r1", rectPts(10, 10, 60, 40), true, "outside", { tabMode: "manual", tabPts: [0.1], tabLen: 3 }), poly("l1", [pt(80, 10), pt(120, 30)], false, "on-line")]),
    clicks: [{ id: "r1", x: 2 * 40, y: 2 * 10 }, { id: "r1", x: 2 * 18, y: 2 * 10 }, { id: "l1", x: 2 * 100, y: 2 * 20 }] },
];

async function runCase(c: TabCase) {
  const { shapes, cam } = await setupCase(c);
  const { outline, outlineFraction, cumulative, autoFractions } = await import("../../src/tabs.ts");
  const MAIN = await import("../../src/main.ts") as any;
  const MM = 2;
  for (const k of c.clicks) {
    const hit = shapes.find((s: any) => s.id === k.id);
    const ring = hit ? outline(hit) : null;
    if (!hit || !ring) continue;
    const num = (v: string, d: number) => { const x = parseFloat(v); return Number.isFinite(x) && x > 0 ? x : d; };
    if (!(Number(hit.tabLen) > 0)) hit.tabLen = num(c.tabW, 5);
    if (!(Number(hit.tabH) > 0)) hit.tabH = num(c.tabH, 1.5);
    if (hit.tabMode !== "manual") {
      let tn = Number(hit.tabN);
      if (tn === 0 || Number.isNaN(tn)) tn = 0;
      hit.tabPts = autoFractions(Math.round(tn));
      hit.tabMode = "manual";
    }
    const fr = outlineFraction(hit, { x: k.x, y: k.y });
    if (!fr) continue;
    const cum = cumulative(ring);
    const l = cum[cum.length - 1];
    const tol = ((Number(hit.tabLen) * MM) / 2 + c.near) / l;
    const pts = hit.tabPts ?? [];
    const near = pts.findIndex((x: number) => { const d = Math.abs(Number(x) - fr.f); return Math.min(d, 1 - d) <= tol; });
    if (near >= 0) pts.splice(near, 1); else pts.push(fr.f);
    hit.tabPts = pts;
  }
  MAIN.state.shapes = shapes;
  const made = await cam.generateGcodeFull(shapes);
  return { after: JSON.parse(JSON.stringify(shapes)), gcode: made.gcode };
}

const at = process.argv.indexOf("--case");
if (at >= 0) {
  process.stdout.write("\u0001" + JSON.stringify(await runCase(CASES[Number(process.argv[at + 1])])));
} else {
  const out = CASES.map((c, i) => {
    const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), "--case", String(i)], { encoding: "utf8", maxBuffer: 1 << 28 });
    const body = r.stdout.split("\u0001")[1];
    if (r.status !== 0 || !body) throw new Error(`${c.name}: ${r.stderr}`);
    const res = JSON.parse(body);
    console.log(`${c.name}: ${res.gcode ? res.gcode.split("\n").length + " lines" : "no G-code"}, tabPts ${res.after.map((s: any) => JSON.stringify(s.tabPts ?? null)).join(" ")}`);
    return { ...c, ...res };
  });
  writeFileSync(new URL("./fixtures/tabtool-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
