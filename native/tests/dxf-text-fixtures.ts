// REFERENCE OF THE DXF IMPORT WITH TEXT (TEXT, MTEXT, ATTRIB) for the twin test of the native trial app (native/src/import.rs).
// The insert lives in src-ui/impmgr.rs (build_shapes / insert_result, Leptos/WebAssembly, needs the browser); here it runs
// headless, written out step by step with the app's own helpers: parseDxf (dxfImport.ts, the reader importdxf.rs as
// WebAssembly), joinPaths / resultBounds (common.ts), createPolyline / createCircle / pathArea / pointInPath
// (shapeTransform.ts), assignPartGroups (editor/parts.ts) and stampImport (reimportMatch.ts).
// The one part that needs the browser is traceText (src-ui/texttool.rs draws the text into a canvas and traces the edges).
// The twin replaces it on both sides with the same fixed stand-in (STUB below: one box per line of text, size from the
// number of characters and the height), so everything around it is compared exactly: reading TEXT/MTEXT (formatting codes,
// %% codes, alignment, MTEXT attachment, blocks), height, rotation, position, the cache of equal texts, groups "text-…",
// origin stamps (handle#loop, layer), placement on the bed and the console lines. The real outlines differ on purpose
// (native: outlines straight from the font, textshape.rs) – see the LOOSE test in import.rs.
// New ids are random in the app: ids and group ids are numbered in order of appearance here and in the test; the import
// run id is fixed ("RUN").
//
// Make the fixtures (after `node scripts/buildWasm.mjs`):
//   node native/tests/dxf-text-fixtures.ts
// writes native/tests/fixtures/dxf-text-twins.json; `cd native && cargo test --release dxf_text` compares.
import { writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { setupCase, type Case } from "./gcode-fixtures.ts";

interface DxfCase extends Case { file: string; dxf: string; bed: [number, number] }

/** the stand-in for traceText (same in import.rs tests): per line one box n·0.6·h wide, h high, lines 1.7·h apart,
 * lower left corner of all at 0/0 */
function stub(text: string, h: number) {
  const lines = text.replace(/\r/g, "").split("\n");
  const loops: { x: number; y: number }[][] = [];
  lines.forEach((line, i) => {
    const n = [...line].length;
    if (!n) return;
    const w = n * 0.6 * h, y0 = -i * h * 1.7, y1 = y0 + h;
    loops.push([{ x: 0, y: y0 }, { x: w, y: y0 }, { x: w, y: y1 }, { x: 0, y: y1 }]);
  });
  let minY = Infinity;
  for (const l of loops) for (const p of l) minY = Math.min(minY, p.y);
  return { loops: loops.map(l => l.map(p => ({ x: p.x, y: p.y - minY }))) };
}

// ------------------------------------------------------------------ DXF files (group code / value pairs)
const pairs = (...kv: (string | number)[]) => kv.map(String).join("\n");
const dxf = (units: number | null, entities: string[], blocks: string[] = []) => [
  ...(units !== null ? [pairs(0, "SECTION", 2, "HEADER", 9, "$INSUNITS", 70, units, 0, "ENDSEC")] : []),
  ...(blocks.length ? [pairs(0, "SECTION", 2, "BLOCKS"), ...blocks, pairs(0, "ENDSEC")] : []),
  pairs(0, "SECTION", 2, "ENTITIES"), ...entities, pairs(0, "ENDSEC", 0, "EOF"),
].join("\n") + "\n";
const lwRect = (h: string, layer: string, x0: number, y0: number, x1: number, y1: number) =>
  pairs(0, "LWPOLYLINE", 5, h, 8, layer, 90, 4, 70, 1, 10, x0, 20, y0, 10, x1, 20, y0, 10, x1, 20, y1, 10, x0, 20, y1);
const circle = (h: string, x: number, y: number, r: number) => pairs(0, "CIRCLE", 5, h, 8, "0", 10, x, 20, y, 40, r);
const line = (h: string, x0: number, y0: number, x1: number, y1: number) => pairs(0, "LINE", 5, h, 8, "0", 10, x0, 20, y0, 11, x1, 21, y1);
const text = (h: string, layer: string, x: number, y: number, ht: number, s: string, extra: (string | number)[] = []) =>
  pairs(0, "TEXT", 5, h, 8, layer, 10, x, 20, y, 40, ht, 1, s, ...extra);
const mtext = (h: string, layer: string, x: number, y: number, ht: number, s: string, extra: (string | number)[] = []) =>
  pairs(0, "MTEXT", 5, h, 8, layer, 10, x, 20, y, 40, ht, ...extra, 1, s);

const CASES: DxfCase[] = [
  {
    name: "plate-with-label", lang: "en", settings: {}, project: {}, bed: [300, 200], file: "plate.dxf",
    dxf: dxf(4, [lwRect("1A", "CUT", 10, 10, 110, 60), circle("1B", 30, 35, 6), text("2A", "TXT", 50, 30, 5, "HELLO")]),
  },
  {
    name: "text-codes-aligned-rotated", lang: "en", settings: {}, project: {}, bed: [300, 200], file: "codes.dxf",
    dxf: dxf(4, [
      text("10", "A", 20, 20, 4, "%%c20 %%d %%p0.1 100%%%"),
      text("11", "A", 0, 0, 3, "Centred", [72, 1, 11, 80, 21, 40, 50, 30]),
      text("12", "B", 120, 90, 2.5, "Turned", [50, -45]),
      text("13", "B", 150, 20, 4, "%%c20 %%d %%p0.1 100%%%"),
      text("14", "B", 10, 10, 4, "   "),
      line("15", 0, 0, 200, 0), line("16", 200, 0, 200, 120),
    ]),
  },
  {
    name: "mtext-formatting", lang: "de", settings: {}, project: {}, bed: [300, 200], file: "notiz.dxf",
    dxf: dxf(4, [
      mtext("20", "NOTE", 20, 150, 3.5, "{\\fArial|b1|i0;Fett} und \\Lunterstrichen\\l\\PZweite Zeile\\~mit\\~Abstand", [71, 1]),
      mtext("21", "NOTE", 150, 100, 5, "Mitte\\Punten", [71, 5, 11, 0.8660254037844387, 21, 0.5]),
      mtext("22", "NOTE", 40, 40, 2, "\\A1;\\H2.5x;Bruch \\S1/2; und \\U+00D8 6", [71, 7]),
      lwRect("23", "RAND", 5, 5, 250, 180),
    ]),
  },
  {
    name: "block-with-text", lang: "fr", settings: {}, project: {}, bed: [300, 200], file: "bloc.dxf",
    dxf: dxf(4, [pairs(0, "INSERT", 5, "30", 8, "0", 2, "TAG", 10, 100, 20, 50, 41, 2, 42, 2, 50, 90)], [
      pairs(0, "BLOCK", 8, "0", 2, "TAG", 70, 0, 10, 0, 20, 0),
      lwRect("31", "0", 0, 0, 30, 10),
      text("32", "LBL", 2, 2, 4, "TAG-1"),
      pairs(0, "ENDBLK"),
    ]),
  },
  {
    name: "text-only-off-bed-inch", lang: "en", settings: {}, project: {}, bed: [300, 200], file: "far.dxf",
    dxf: dxf(1, [text("40", "0", -2, -1, 0.5, "Off bed"), mtext("41", "0", 10, 10, 0.25, "Two\\Plines", [71, 3])]),
  },
  {
    name: "too-large-text-es", lang: "es", settings: {}, project: {}, bed: [300, 200], file: "grande.dxf",
    dxf: dxf(null, [text("50", "0", 0, 0, 120, "HUGE TEXT"), text("51", "0", 0, 200, 120, "HUGE TEXT")]),
  },
  {
    name: "no-shapes-only-empty-text", lang: "it", settings: {}, project: {}, bed: [300, 200], file: "vuoto.dxf",
    dxf: dxf(4, [text("60", "0", 5, 5, 3, "  "), mtext("61", "0", 5, 5, 3, "{}")]),
  },
];

async function runCase(c: DxfCase) {
  const { i18n } = await setupCase({ ...c, project: { format: "cnc-craft-project", version: 1, bed: { w: c.bed[0], h: c.bed[1] }, shapes: [], machineMode: "mill" } });
  const t = i18n.t;
  const { parseDxf } = await import("../../src/importers/dxfImport.ts");
  const { joinPaths, resultBounds } = await import("../../src/importers/common.ts");
  const { createPolyline, createCircle, newId, MM_TO_PIXEL, pathArea, pointInPath } = await import("../../src/shapeTransform.ts");
  const { assignPartGroups } = await import("../../src/editor/parts.ts");
  const { stampImport } = await import("../../src/reimportMatch.ts");
  const name = c.file, run = "RUN", autoModes = true;
  const log: string[] = [];
  let res: any;
  try { res = await parseDxf(c.dxf); } catch (e: any) { return { error: e.message, log, shapes: [] }; }
  const warn = () => { for (const w of res.warnings) log.push(`${t("log.note")} ${w}`); };

  // build_shapes (place = true)
  const textPaths: any[] = [];
  const traced = new Map<string, any>();
  res.texts.forEach((tx: any, textIdx: number) => {
    const font = tx.font || "Arial";
    const key = `${font}\u0000${tx.height}\u0000${tx.text}`;
    let tr = traced.get(key);
    if (tr === undefined) { tr = stub(tx.text, tx.height); traced.set(key, tr); }
    if (!tr) return;
    const rad = (Number(tx.rotation) * Math.PI) / 180, co = Math.cos(rad), si = Math.sin(rad);
    tr.loops.forEach((lp: any[], k: number) => {
      textPaths.push({
        textIdx, keys: tx.keys == null ? undefined : tx.keys.map((key: string) => `${key}#${k}`), layer: tx.layer,
        pts: lp.map(q => ({ x: Number(tx.x) + q.x * co - q.y * si, y: Number(tx.y) + q.x * si + q.y * co })), closed: true,
      });
    });
  });
  const paths = joinPaths(res.paths, 0.01);
  const b = resultBounds({ ...res, paths: paths.concat(textPaths) });
  if (!b) {
    log.push(t("imp.noShapes", { name }));
    warn();
    return { log, shapes: [] };
  }
  const [bw, bh] = c.bed;
  const inside = b.minX >= -1e-6 && b.minY >= -1e-6 && b.maxX <= bw + 1e-6 && b.maxY <= bh + 1e-6;
  const [dx, dy] = inside ? [0, 0] : [10 - b.minX, 10 - b.minY];
  const mm = MM_TO_PIXEL;
  const pmap = (pts: any[]) => pts.map(p => ({ x: (p.x + dx) * mm, y: (p.y + dy) * mm }));
  const closed: any[] = [];
  paths.forEach((p: any, idx: number) => {
    if (!p.closed || p.pts.length < 3) return;
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const q of p.pts) { x0 = Math.min(x0, q.x); y0 = Math.min(y0, q.y); x1 = Math.max(x1, q.x); y1 = Math.max(y1, q.y); }
    closed.push({ key: `path${idx}`, area: Math.abs(pathArea(p.pts)), probe: p.pts[0], bx: [x0, y0, x1, y1], path: p.pts });
  });
  res.circles.forEach((ci: any, idx: number) => {
    closed.push({ key: `circle${idx}`, area: Math.PI * ci.r * ci.r, probe: { x: ci.cx + ci.r, y: ci.cy }, bx: [ci.cx - ci.r, ci.cy - ci.r, ci.cx + ci.r, ci.cy + ci.r], circ: ci });
  });
  closed.sort((a, b2) => b2.area - a.area);
  const depth = new Map<string, number>();
  closed.forEach((cl, i) => {
    let d = 0;
    for (const o of closed.slice(0, i)) {
      const [x0, y0, x1, y1] = o.bx;
      if (cl.probe.x < x0 || cl.probe.x > x1 || cl.probe.y < y0 || cl.probe.y > y1) continue;
      const inO = o.path ? pointInPath(cl.probe.x, cl.probe.y, o.path) : Math.hypot(cl.probe.x - o.circ.cx, cl.probe.y - o.circ.cy) < o.circ.r;
      if (o.area > cl.area && inO) d++;
    }
    depth.set(cl.key, d);
  });
  const modeFor = (key: string) => (!autoModes ? "on-line" : (depth.get(key) ?? 0) % 2 === 0 ? "outside" : "inside");
  const toFile = [1, 0, 0, 1, -dx * mm, -dy * mm];
  const stamp = (s: any, o: any) => stampImport(s, dx || dy ? (toFile as any) : null, { f: run, k: o.keys, l: o.layer } as any);
  const shapes: any[] = [];
  paths.forEach((p: any, idx: number) => {
    if (p.pts.length < 2) return;
    const s = createPolyline(pmap(p.pts), p.closed, p.closed ? modeFor(`path${idx}`) : "on-line", { source: name });
    shapes.push(s);
    stamp(s, p);
  });
  res.circles.forEach((ci: any, idx: number) => {
    const s = createCircle((ci.cx + dx) * mm, (ci.cy + dy) * mm, ci.r * mm, modeFor(`circle${idx}`));
    s.source = name;
    stamp(s, ci);
    shapes.push(s);
  });
  const parts = assignPartGroups(shapes);
  const groups = new Map<number, string>();
  for (const p of textPaths) {
    let gid = groups.get(p.textIdx);
    if (gid === undefined) { gid = `text-${newId()}`; groups.set(p.textIdx, gid); }
    const s = createPolyline(pmap(p.pts), true, "on-line", { groupId: gid, isText: true, source: name });
    shapes.push(s);
    stamp(s, p);
  }
  const open = paths.filter((p: any) => !p.closed).length;

  // insert_result
  log.push(`[Import] ${name}: ${res.info}`);
  let msg = t("imp.inserted", { parts: parts + groups.size, n: shapes.length, w: (b.maxX - b.minX).toFixed(1), h: (b.maxY - b.minY).toFixed(1) });
  if (open) msg += ", " + t("imp.openLines", { n: open });
  if (!inside) msg += " " + t("imp.moved");
  log.push(msg);
  if (res.texts.length) log.push(t("imp.texts", { n: res.texts.length }));
  if (b.maxX - b.minX > bw || b.maxY - b.minY > bh) log.push(t("imp.tooLarge"));
  warn();

  // ids in order of appearance
  const out = JSON.parse(JSON.stringify(shapes));
  const ids = new Map<string, string>(), gids = new Map<string, string>();
  for (const s of out) {
    ids.set(s.id, "#" + (ids.size + 1)); s.id = ids.get(s.id);
    if (typeof s.groupId === "string") { if (!gids.has(s.groupId)) gids.set(s.groupId, "g#" + (gids.size + 1)); s.groupId = gids.get(s.groupId); }
  }
  return { log, shapes: out, texts: res.texts };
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
    console.log(`${cs.name}: ${res.error ?? `${res.shapes.length} shapes, ${res.texts?.length ?? 0} texts`} – ${res.log.at(-1) ?? ""}`);
    const { project: _p, settings: _s, ...rest } = cs;
    return { ...rest, ...res };
  });
  writeFileSync(new URL("./fixtures/dxf-text-twins.json", import.meta.url), JSON.stringify(out, null, 1) + "\n");
}
