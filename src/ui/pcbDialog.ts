/**
 * PLATINEN-FENSTER (Fräse): Gerber- und Bohrdateien (einzeln oder als ZIP) → Isolationsbahnen, Löcher, Kontur als Formen.
 * Gerechnet wird in src/pcb/ (Isolation im Hintergrund-Thread). Das Fenster fügt nur Formen ein; gestartet wird nichts.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { state } from "../main";
import { addTool, getTools, MillingTool } from "../toolLibrary";
import { bedSizeMm, options } from "../editor/editorState";
import { checkpoint } from "../editor/history";
import { createCircle, createPolyline, newId, MM_TO_PIXEL } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { inflateLimited } from "../importers/inflateLimit";
import { readZipDirectory, readZipEntry } from "../importers/meshImport";
import { decodeText } from "../importers/common";
import { boardOf, buildDescs, holeMode, holesOff, PcbFile, pickHoleTool, readPcbFile, Role, Board } from "../pcb/pcbJob";
import { bySize } from "../pcb/excellon";
import { gerberBox } from "../pcb/gerber";
import { cutWidth, isolate, IsoJob, IsoResult } from "../pcb/field";
import { importInApp, readInRust } from "../importers/importRust";
import { loadRustUi } from "../rustUi";
import { smallStart } from "../rustSmallPaint";

const KEY = "cnc_craft_pcb";
const ZIP_MAX = 32 * 1024 * 1024, TEXT_MAX = 60 * 1024 * 1024;
const ROLES: Role[] = ["top", "bottom", "outline", "drill", "ignore"];

function esc(s: string): string {
  return s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
}

/** Gehört die Datei ins Platinen-Fenster? (Endung; bei mehrdeutigen Endungen der Inhalt) */
export const PCB_EXTENSIONS = ["gbr", "ger", "gtl", "gbl", "gko", "gm1", "gm3", "gml", "cmp", "sol", "pho", "drl", "xln", "exc", "drd", "zip"];

async function filesFrom(name: string, bytes: Uint8Array): Promise<PcbFile[]> {
  if (bytes[0] === 0x50 && bytes[1] === 0x4b) {
    const out: PcbFile[] = [];
    let total = 0;
    for (const e of readZipDirectory(bytes).slice(0, 300)) {
      if (e.name.endsWith("/") || /__MACOSX|\.(pdf|png|jpe?g|csv|step|stp|wrl|gbrjob)$/i.test(e.name)) continue;
      const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength), start = e.offset + 30 + dv.getUint16(e.offset + 26, true) + dv.getUint16(e.offset + 28, true);
      let data: Uint8Array;
      if (e.method === 8) data = await inflateLimited(bytes.subarray(start, start + e.compSize), "deflate-raw", ZIP_MAX).catch(err => { if (String(err).includes("too-big") || e.size > ZIP_MAX) throw err; return readZipEntry(bytes, e); });
      else data = await readZipEntry(bytes, e);
      total += data.length;
      if (total > TEXT_MAX) throw new Error("too-big");
      const f = await readPcbFile(e.name, decodeText(data));
      if (f) out.push(f);
    }
    return out;
  }
  if (bytes.length > TEXT_MAX) throw new Error("too-big");
  const f = await readPcbFile(name, decodeText(bytes));
  return f ? [f] : [];
}

/** Offenes Fenster: weitere Dateien kommen dazu */
let current: ((files: PcbFile[]) => void) | null = null;
/** Rust-Fenster wird noch geladen: diese Dateien kommen hinein */
let loading: PcbFile[] | null = null;

export async function openPcb(name: string, bytes: Uint8Array, log: (s: string) => void, redraw: () => void): Promise<void> {
  const files = await filesFrom(name, bytes);
  if (!files.length) { log(t("pcb.notPcb", { name })); return; }
  if (current && document.getElementById("pcb-overlay")) { current(files); return; }
  if (options.rust2d) {
    // beim ersten Mal lädt Rust noch: Dateien, die so lange nachkommen, gehören ins selbe Fenster
    if (loading) { loading.push(...files.filter(m => !loading!.some(f => f.name === m.name))); return; }
    loading = files.slice();
    void loadRustUi().then(ui => {
      const all = loading!;
      loading = null;
      if (ui?.open_pcb && options.rust2d) showRust(ui, all, log, redraw); else showTs(all, log, redraw);
    });
    return;
  }
  showTs(files, log, redraw);
}

type Opt = { v: string; label: string; sel: boolean };
type FileRow = { i: number; name: string; short: string; opts: Opt[] };
type HoleRow = { d: number; label: string; opts: Opt[] };
type Status = { vals: Record<string, string>; checks: Record<string, boolean>; side: string; info: string; warn: string; okOff: boolean };
/** Was das Fenster anzeigt – im bisherigen Fenster das DOM, im Rust-Fenster eine Meldung an Rust */
type Out = {
  files(rows: FileRow[]): void;
  holes(rows: HoleRow[]): void;
  width(text: string): void;
  status(s: Status): void;
  canvas(): HTMLCanvasElement | null;
  alive(): boolean;
  remove(): void;
};

const NUMS: [string, "x" | "y" | "thick" | "isoDepth" | "passes" | "overlap" | "drillMore" | "outMore", number, number][] = [
  ["pcb-x", "x", -5000, 5000], ["pcb-y", "y", -5000, 5000], ["pcb-thick", "thick", 0.1, 20], ["pcb-iso-depth", "isoDepth", 0.01, 2], ["pcb-passes", "passes", 1, 40],
  ["pcb-overlap", "overlap", 0, 90], ["pcb-drill-more", "drillMore", 0, 5], ["pcb-out-more", "outMore", 0, 5]];
const CHECKS: [string, "isoOn" | "drillOn" | "outOn" | "tabs"][] = [["pcb-iso-on", "isoOn"], ["pcb-drill-on", "drillOn"], ["pcb-out-on", "outOn"], ["pcb-tabs", "tabs"]];
const vbits = () => getTools().filter(x => x.type === "vbit" || x.type === "chamfer" || x.type === "endmill");
const mills = () => getTools().filter(x => x.type === "endmill" || x.type === "bullnose");
const toolOpts = (list: MillingTool[], sel: string): Opt[] => list.map(x => ({ v: x.id, label: `${x.name} · Ø${x.diameter}`, sel: x.id === sel }));

/** Rechnen, Zeichnen in den Canvas und Einfügen – für beide Fenster gleich */
function pcbCtl(first: PcbFile[], log: (s: string) => void, redraw: () => void, out: Out) {
  const files = first.slice();
  const o = { side: "top" as "top" | "bottom", x: 10, y: 10, thick: 1.6, isoOn: true, isoTool: "", isoDepth: 0.1, passes: 2, overlap: 40, drillOn: true, drillMore: 0.3, outOn: true, outTool: "", outMore: 0.2, tabs: true };
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || "{}");
    for (const k of Object.keys(o) as (keyof typeof o)[]) if (typeof s[k] === typeof o[k] && (typeof s[k] !== "number" || Number.isFinite(s[k]))) (o as any)[k] = s[k];
  } catch { /* Standard */ }
  if (o.side !== "bottom") o.side = "top";
  const pick = (id: string, list: MillingTool[], want: (x: MillingTool) => boolean) => (list.some(x => x.id === id) ? id : (list.find(want) || list[0])?.id || "");
  // V-Stichel, sonst der kleinste Fräser
  const finest = Math.min(...vbits().map(x => x.diameter));
  o.isoTool = pick(o.isoTool, vbits(), vbits().some(x => x.type === "vbit") ? x => x.type === "vbit" : x => x.diameter === finest);
  o.outTool = pick(o.outTool, mills(), x => x.diameter >= 1 && x.diameter <= 2.5);
  const tool = (id: string) => getTools().find(x => x.id === id) || null;
  /** Loch-Ø → Werkzeug-ID, "new" = Bohrer anlegen, "" = auslassen */
  const holeTool = new Map<number, string>();
  const key = (d: number) => Math.round(d * 100) / 100;
  const save = () => { try { localStorage.setItem(KEY, JSON.stringify(o)); } catch { /* egal */ } };

  let board: Board | null = null, iso: IsoResult | null = null, isoErr = "", busy = false, run = 0;
  const copperFile = () => files.filter(f => f.role === o.side && f.gerber);
  const copperObjs = () => copperFile().flatMap(f => f.gerber!.objs);

  // ---- Listen ----
  const drawFiles = () => {
    out.files(files.map((f, i) => ({ i, name: f.name, short: f.name.replace(/^.*[\\/]/, ""),
      opts: ROLES.filter(r => (f.drill ? r === "drill" || r === "ignore" : r !== "drill")).map(r => ({ v: r, label: t("pcb.role." + r), sel: r === f.role })) })));
  };
  const sizes = () => {
    const m = new Map<number, number>();
    for (const s of bySize([...(board?.holes ?? []), ...(board?.slots ?? []).map(s => ({ x: 0, y: 0, d: s.d }))])) m.set(s.d, s.holes.length);
    return m;
  };
  const drawHoles = () => {
    const tools = getTools();
    out.holes([...sizes()].map(([d, n]) => {
      if (!holeTool.has(d)) holeTool.set(d, pickHoleTool(d, tools)?.id ?? (d <= 3.2 ? "new" : ""));
      const sel = holeTool.get(d)!, fit = tools.filter(x => holeMode(d, x) !== "no");
      return { d, label: `${n} × Ø ${d.toFixed(2)}`, opts: [
        ...fit.map(x => ({ v: x.id, label: `${t(holeMode(d, x) === "drill" ? "pcb.hole.drill" : "pcb.hole.mill")}: ${x.name}`, sel: x.id === sel })),
        { v: "new", label: t("pcb.hole.new", { d: d.toFixed(2) }), sel: sel === "new" },
        { v: "", label: t("pcb.hole.skip"), sel: sel === "" }] };
    }));
  };

  // ---- Rechnen ----
  const compute = () => {
    board = boardOf(files);
    drawHoles();
    iso = null; isoErr = "";
    const my = ++run;
    const it = tool(o.isoTool), objs = copperObjs();
    const w = it ? cutWidth(it, o.isoDepth) : 0;
    out.width(it ? t("pcb.width", { w: w.toFixed(3) }) : t("pcb.noIsoTool"));
    if (!o.isoOn || !it || !objs.length || !board || !(w > 0.01)) { busy = false; refresh(); return; }
    // Kupfer kann über die Platine hinausragen – das Raster deckt beides ab
    const cb = gerberBox(objs), b = board.box;
    // ohne dunkles Kupfer (oder ohne Antwort von Rust) gibt es nichts zu isolieren
    if (!cb) { busy = false; refresh(); return; }
    const box = { x0: Math.min(b.x0, cb.x0), y0: Math.min(b.y0, cb.y0), x1: Math.max(b.x1, cb.x1), y1: Math.max(b.y1, cb.y1) };
    if ((box.x1 - box.x0) > 1200 || (box.y1 - box.y0) > 1200) { isoErr = t("pcb.tooBig"); busy = false; refresh(); return; }
    const job: IsoJob = { objs, box, width: w, passes: o.passes, overlap: o.overlap / 100 };
    busy = true; refresh();
    const done = (r: IsoResult | null, err = "") => { if (my !== run || !out.alive()) return; iso = r; isoErr = err; busy = false; refresh(); };
    // dieselbe Rechnung sofort als WebAssembly (kurz warten, damit „rechnet …“ erst angezeigt wird)
    const inWindow = () => {
      if (my !== run || !out.alive()) return;
      setTimeout(() => { try { done(isolate(job)); } catch (e) { done(null, String(e)); } }, 20);
    };
    // in der App rechnet Rust die Isolationsbahnen über die Brücke (pcbiso.rs, pcb_isolate); sonst als WebAssembly
    if (!importInApp()) { inWindow(); return; }
    // über JSON wird „unendlich“ (keine enge Stelle) zu null – zurück auf Infinity wie im Fenster
    void readInRust<IsoResult | null>("pcb_isolate", { job }, () => null,
      { usable: r => !!r && Array.isArray(r.lines) && Array.isArray(r.copper) && Array.isArray(r.bridges) && Number.isFinite(r.nets) && Number.isFinite(r.h) })
      .then(r => { if (r) done({ ...r, minGap: r.minGap ?? Infinity }); else inWindow(); }, () => inWindow());
  };
  let timer = 0;
  const later = () => { clearTimeout(timer); timer = window.setTimeout(() => { if (out.alive()) compute(); }, 250); };

  // ---- Anzeige ----
  const view = { k: 1, x: 0, y: 0, set: false };
  const fit = (cv: HTMLCanvasElement) => {
    const b = board?.box;
    const W = cv.clientWidth || 600, H = cv.clientHeight || 400;
    if (!b) return;
    view.k = Math.min((W - 30) / Math.max(1, b.x1 - b.x0), (H - 30) / Math.max(1, b.y1 - b.y0));
    view.x = W / 2 - (b.x0 + b.x1) / 2 * view.k; view.y = H / 2 + (b.y0 + b.y1) / 2 * view.k; view.set = true;
  };
  const draw = () => {
    const cv = out.canvas();
    if (!cv) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1), W = cv.clientWidth, H = cv.clientHeight;
    if (!W || !H) return;
    if (cv.width !== Math.round(W * dpr) || cv.height !== Math.round(H * dpr)) { cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr); }
    // Schalter „Rust“: über die gemeinsame Rust-Fläche (rustSmallPaint.ts; Rust rechnet selbst mit dpr), sonst wie bisher
    const sm = smallStart(cv, dpr, draw), ctx = sm.ctx;
    if (!sm.rust) ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = "#14171b"; ctx.fillRect(0, 0, W, H);
    if (!board) { sm.end(); return; }
    if (!view.set) fit(cv);
    const b = board.box, mir = o.side === "bottom";
    // Rückseite: so gezeigt, wie sie auf der Maschine liegt (gespiegelt)
    const X = (x: number) => (mir ? b.x0 + b.x1 - x : x) * view.k + view.x, Y = (y: number) => view.y - y * view.k;
    const path = (pts: { x: number; y: number }[], closed: boolean) => { pts.forEach((p, i) => (i ? ctx.lineTo(X(p.x), Y(p.y)) : ctx.moveTo(X(p.x), Y(p.y)))); if (closed) ctx.closePath(); };
    ctx.beginPath();
    if (board.loops.length) { for (const l of board.loops) path(l, true); } else ctx.rect(Math.min(X(b.x0), X(b.x1)), Y(b.y1), (b.x1 - b.x0) * view.k, (b.y1 - b.y0) * view.k);
    ctx.fillStyle = "#1d4d33"; ctx.fill("evenodd");
    if (iso) { ctx.beginPath(); for (const l of iso.copper) path(l, true); ctx.fillStyle = "#c98a4b"; ctx.fill("evenodd"); }
    else { // noch nicht gerechnet: grob aus den Grundformen
      ctx.fillStyle = "#8a6238"; ctx.strokeStyle = "#8a6238"; ctx.lineCap = "round";
      for (const q of copperObjs()) {
        if (!q.dark) continue;
        if (q.k === "stroke") { ctx.beginPath(); ctx.lineWidth = Math.max(0.5, 2 * q.r * view.k); ctx.moveTo(X(q.a[0]), Y(q.a[1])); ctx.lineTo(X(q.b[0]), Y(q.b[1])); ctx.stroke(); }
        else if (q.k === "poly") { ctx.beginPath(); path(q.p.map(([x, y]) => ({ x, y })), true); ctx.fill(); }
        else for (const p of q.parts) if (p.on) { ctx.beginPath(); if ("c" in p) ctx.arc(X(p.c[0]), Y(p.c[1]), p.c[2] * view.k, 0, 7); else path(p.p.map(([x, y]) => ({ x, y })), true); ctx.fill(); }
      }
    }
    if (iso && o.isoOn) {
      const it = tool(o.isoTool), w = it ? cutWidth(it, o.isoDepth) : 0.1;
      ctx.lineCap = ctx.lineJoin = "round"; ctx.lineWidth = Math.max(0.7, w * view.k); ctx.strokeStyle = "rgba(120,200,255,0.75)";
      ctx.beginPath(); for (const l of iso.lines) path(l.pts, l.closed); ctx.stroke();
    }
    if (o.drillOn) {
      for (const h of board.holes) { const skip = !holeTool.get(key(h.d)); ctx.beginPath(); ctx.arc(X(h.x), Y(h.y), Math.max(1, h.d / 2 * view.k), 0, 7); ctx.fillStyle = skip ? "rgba(255,90,90,0.85)" : "#0b0d10"; ctx.fill(); ctx.lineWidth = 1; ctx.strokeStyle = "rgba(255,255,255,0.5)"; ctx.stroke(); }
      for (const s of board.slots) { ctx.beginPath(); path(s.pts.map(([x, y]) => ({ x, y })), false); ctx.lineCap = "round"; ctx.lineWidth = Math.max(1, s.d * view.k); ctx.strokeStyle = holeTool.get(key(s.d)) ? "#0b0d10" : "rgba(255,90,90,0.85)"; ctx.stroke(); }
    }
    if (o.outOn) { ctx.beginPath(); for (const l of board.loops) path(l, true); ctx.lineWidth = 1.5; ctx.strokeStyle = "#ffe08a"; ctx.stroke(); }
    if (iso) for (const q of iso.bridges.slice(0, 400)) { ctx.beginPath(); ctx.arc(X(q.x), Y(q.y), 7, 0, 7); ctx.lineWidth = 2; ctx.strokeStyle = "#ff4d4d"; ctx.stroke(); }
    sm.end();
  };

  const refresh = () => {
    const b = board?.box, warn: string[] = [];
    const info = !b ? t("pcb.nothing")
      : t("pcb.info", { w: (b.x1 - b.x0).toFixed(2), h: (b.y1 - b.y0).toFixed(2), n: board!.holes.length + board!.slots.length }) + " "
        + (busy ? t("pcb.busy") : iso ? t("pcb.infoIso", { n: iso.lines.length, nets: iso.nets }) : "");
    if (b) {
      if (o.isoOn && !copperFile().length) warn.push(t("pcb.warnNoCopper", { side: t("pcb.side." + o.side) }));
      if (isoErr) warn.push(isoErr);
      const iw = tool(o.isoTool) ? cutWidth(tool(o.isoTool)!, o.isoDepth) : 0;
      if (o.isoOn && iw > 0.6) warn.push(t("pcb.warnWide", { w: iw.toFixed(2) }));
      if (iso?.bridges.length) warn.push(t("pcb.warnBridges", { n: iso.bridges.length, g: iso.minGap < iso.h ? "< " + iso.h.toFixed(2) : iso.minGap.toFixed(2) }));
      if (iso && iso.h > 0.06) warn.push(t("pcb.warnCoarse", { h: iso.h.toFixed(2) }));
      if (o.outOn && !board!.loops.length) warn.push(t("pcb.warnNoOutline"));
      if (o.outOn && board!.open) warn.push(t("pcb.warnOpen", { n: board!.open }));
      const off = holesOff(board!);
      if (off) warn.push(t("pcb.warnHolesOff", { n: off }));
      if (files.some(f => f.role === "drill" && f.drill?.guessed)) warn.push(t("pcb.warnFormat"));
      const skip = [...sizes()].filter(([d]) => !holeTool.get(d)).reduce((a, [, n]) => a + n, 0);
      if (o.drillOn && skip) warn.push(t("pcb.warnSkip", { n: skip }));
      const bad = new Set(files.filter(f => f.role !== "ignore").flatMap(f => [...(f.gerber?.warnings ?? []), ...(f.drill?.warnings ?? [])]));
      if (bad.size) warn.push(t("pcb.warnRead", { list: [...bad].map(x => t("pcb.read." + x)).join(", ") }));
      const bed = bedSizeMm();
      if (o.x < 0 || o.y < 0 || o.x + b.x1 - b.x0 > bed.w || o.y + b.y1 - b.y0 > bed.h) warn.push(t("pcb.warnBed", { w: bed.w, h: bed.h }));
    }
    out.status({
      vals: Object.fromEntries(NUMS.map(([id, k]) => [id, String(o[k])])),
      checks: Object.fromEntries(CHECKS.map(([id, k]) => [id, o[k]])),
      side: o.side, info, warn: warn.map(x => "⚠ " + x).join("\n"),
      okOff: !board || busy || !((o.isoOn && iso?.lines.length) || (o.drillOn && (board.holes.length || board.slots.length)) || (o.outOn && board.loops.length)),
    });
    draw();
  };

  // ---- Bedienung ----
  const onResize = () => draw();
  const close = () => { run++; clearTimeout(timer); current = null; window.removeEventListener("resize", onResize); out.remove(); };
  const ok = () => {
    if (!board || busy) return;
    save();
    // fehlende Bohrer anlegen (Schnittwerte vorsichtig: Platine, Hartmetall)
    const made = new Map<number, MillingTool>();
    const need = new Set(o.drillOn ? [...sizes().keys()] : []);
    for (const d of need) if (holeTool.get(d) === "new") made.set(d, addTool({ name: t("pcb.drillName", { d: d.toFixed(2) }), type: "drill", diameter: d, shankDia: 3.175, fluteLen: Math.max(8, d * 8), length: 38, flutes: 2, angle: 130, stepZ: Math.max(0.2, Math.min(1, d)), feedrate: 120, plungeFeed: 120, rpm: 20000 }));
    const holeFor = (d: number) => { const k = key(d); return made.get(k) ?? tool(holeTool.get(k) || ""); };
    const mirror = o.side === "bottom";
    const it = tool(o.isoTool), ot = tool(o.outTool);
    const built = buildDescs(board, {
      at: { x: o.x, y: o.y }, mirror,
      iso: o.isoOn && iso && it ? { lines: iso.lines, toolId: it.id, depth: o.isoDepth } : null,
      drill: o.drillOn ? { tool: holeFor, depth: o.thick + o.drillMore } : null,
      outline: o.outOn && ot ? { tool: ot, depth: o.thick + o.outMore, tabs: o.tabs } : null,
    });
    if (!built) { log(t("pcb.noRust")); return; }
    const { descs, skipped } = built;
    if (!descs.length) { log(t("pcb.nothing")); return; }
    const group: Record<string, string> = { iso: "pcb-" + newId(), hole: "pcb-" + newId(), slot: "", outline: "" };
    group.slot = group.hole; group.outline = "pcb-" + newId();
    const shapes = descs.map(d => {
      const px = d.pts.map(p => ({ x: p.x * MM_TO_PIXEL, y: p.y * MM_TO_PIXEL }));
      const s = d.type === "circle" ? createCircle(px[0].x, px[0].y, d.r * MM_TO_PIXEL, d.mode) : createPolyline(px, d.closed, d.mode);
      s.millingDepth = +d.depth.toFixed(3);
      s.toolId = d.toolId;
      s.groupId = group[d.kind];
      if (d.tabs) { s.tabN = 4; s.tabLen = 3; s.tabH = Math.min(0.8, o.thick / 2); }
      return s;
    });
    state.shapes = [...state.shapes, ...shapes];
    state.selectedShapeIds = shapes.map(s => s.id);
    updateDimensionInputs(null);
    checkpoint();
    redraw();
    log(t("pcb.inserted", { iso: descs.filter(d => d.kind === "iso").length, holes: descs.filter(d => d.kind === "hole" || d.kind === "slot").length, out: descs.filter(d => d.kind === "outline").length }));
    if (made.size) log(t("pcb.madeDrills", { n: made.size }));
    if (skipped) log(t("pcb.warnSkip", { n: skipped }));
    if (iso?.bridges.length && o.isoOn) log(t("pcb.warnBridges", { n: iso.bridges.length, g: iso.minGap < iso.h ? "< " + iso.h.toFixed(2) : iso.minGap.toFixed(2) }));
    log(t("pcb.hint"));
    close();
  };

  return {
    /** Eingabe in ein Zahlenfeld (Kennung, Text im Feld) */
    num(id: string, value: string) {
      const e = NUMS.find(n => n[0] === id);
      if (!e) return;
      const [, k, lo, hi] = e, v = parseFloat(value);
      if (!Number.isFinite(v) || v < lo || v > hi) return;
      o[k] = k === "passes" ? Math.round(v) : v;
      if (k === "isoDepth" || k === "passes" || k === "overlap") later(); else refresh();
    },
    /** Zahlenfeld verlassen: zeigt wieder den gültigen Wert */
    changed: () => refresh(),
    check(id: string, on: boolean) { const e = CHECKS.find(c => c[0] === id); if (!e) return; o[e[1]] = on; if (e[1] === "isoOn") compute(); else refresh(); },
    side(v: string) { o.side = v === "bottom" ? "bottom" : "top"; compute(); },
    isoTool(v: string) { o.isoTool = v; compute(); },
    outTool(v: string) { o.outTool = v; refresh(); },
    role(i: number, v: string) { if (!files[i]) return; files[i].role = v as Role; view.set = false; compute(); },
    hole(d: number, v: string) { holeTool.set(d, v); refresh(); },
    ok, close,
    /** Startwerte der Auswahllisten (Werkzeuge stehen beim Öffnen fest wie bisher) */
    tools: () => ({ iso: toolOpts(vbits(), o.isoTool), out: toolOpts(mills(), o.outTool) }),
    start() {
      const cv = out.canvas();
      if (cv) {
        let drag: { x: number; y: number } | null = null;
        cv.addEventListener("pointerdown", e => { drag = { x: e.clientX, y: e.clientY }; cv.setPointerCapture(e.pointerId); cv.style.cursor = "grabbing"; });
        cv.addEventListener("pointermove", e => { if (!drag) return; view.x += e.clientX - drag.x; view.y += e.clientY - drag.y; drag = { x: e.clientX, y: e.clientY }; draw(); });
        const drop = () => { drag = null; cv.style.cursor = "grab"; };
        cv.addEventListener("pointerup", drop); cv.addEventListener("pointercancel", drop);
        cv.addEventListener("dblclick", () => { fit(cv); draw(); });
        cv.addEventListener("wheel", e => {
          e.preventDefault();
          const r = cv.getBoundingClientRect(), mx = e.clientX - r.left, my = e.clientY - r.top, f = Math.exp(-e.deltaY * 0.0015), k = Math.max(0.2, Math.min(2000, view.k * f));
          view.x = mx - (mx - view.x) * k / view.k; view.y = my - (my - view.y) * k / view.k; view.k = k;
          draw();
        }, { passive: false });
      }
      window.addEventListener("resize", onResize);
      current = more => { files.push(...more.filter(m => !files.some(f => f.name === m.name))); drawFiles(); view.set = false; later(); };
      // nur eine Kupferlage da: diese Seite zeigen
      const autoSide = () => { const has = (r: Role) => files.some(f => f.role === r); if (!has(o.side)) { if (has("top")) o.side = "top"; else if (has("bottom")) o.side = "bottom"; } };
      autoSide();
      drawFiles();
      refresh();
      // etwas warten: beim Öffnen mehrerer Dateien kommen die nächsten gleich hinterher
      timer = window.setTimeout(() => { if (out.alive()) { autoSide(); view.set = false; compute(); } }, 150);
    },
  };
}

const optHtml = (l: Opt[]) => l.map(x => `<option value="${esc(x.v)}"${x.sel ? " selected" : ""}>${esc(x.label)}</option>`).join("");

function showTs(first: PcbFile[], log: (s: string) => void, redraw: () => void) {
  document.getElementById("pcb-overlay")?.remove();
  const num = (id: string, label: string, unit = "mm", step = "0.1", tipKey = "") =>
    `<div class="dlg-row"${tipKey ? ` data-tip="${esc(t(tipKey))}"` : ""}><span>${esc(t(label))}</span><span class="dlg-num"><input id="${id}" type="number" step="${step}" class="prop-input"><em>${unit}</em></span></div>`;
  const ov = document.createElement("div");
  ov.id = "pcb-overlay";
  ov.className = "dlg-overlay";
  const $ = <E extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector("#" + id) as E;
  const ctl = pcbCtl(first, log, redraw, {
    files: rows => {
      $<HTMLElement>("pcb-files").innerHTML = rows.map(f => `<div class="dlg-row"><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:150px;" data-tip="${esc(f.name)}">${esc(f.short)}</span>
      <select class="prop-input" data-file="${f.i}" style="width:118px;">${optHtml(f.opts)}</select></div>`).join("");
    },
    holes: rows => {
      $<HTMLElement>("pcb-holes").innerHTML = rows.map(h => `<div class="dlg-row"><span>${h.label}</span><select class="prop-input" data-hole="${h.d}" style="width:170px;">
        ${optHtml(h.opts)}</select></div>`).join("");
    },
    width: text => { $<HTMLElement>("pcb-width").textContent = text; },
    status: s => {
      for (const [id, v] of Object.entries(s.vals)) if (document.activeElement !== $(id)) $(id).value = v;
      for (const [id, on] of Object.entries(s.checks)) $(id).checked = on;
      $<HTMLSelectElement>("pcb-side").value = s.side;
      $<HTMLElement>("pcb-info").textContent = s.info;
      $<HTMLElement>("pcb-warn").textContent = s.warn;
      $<HTMLButtonElement>("pcb-ok").disabled = s.okOff;
    },
    canvas: () => $<HTMLCanvasElement>("pcb-cv"),
    alive: () => ov.isConnected,
    remove: () => ov.remove(),
  });
  const tools = ctl.tools();
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:min(1080px, calc(100vw - 32px));">
      <h3>🔌 ${esc(t("pcb.title"))}</h3>
      <div class="c3d-grid">
        <div class="c3d-form">
          <div class="c3d-sec">${esc(t("pcb.files"))}</div>
          <div id="pcb-files"></div>
          <div class="dlg-hint">${esc(t("pcb.filesHint"))}</div>
          <div class="dlg-row"><span>${esc(t("pcb.side"))}</span><select id="pcb-side" class="prop-input" style="width:auto;">
            <option value="top">${esc(t("pcb.side.top"))}</option><option value="bottom">${esc(t("pcb.side.bottom"))}</option></select></div>
          ${num("pcb-x", "c3d.posX")}${num("pcb-y", "c3d.posY")}${num("pcb-thick", "pcb.thick")}
          <div class="c3d-sec"><label class="eng-ck"><input type="checkbox" id="pcb-iso-on"> ${esc(t("pcb.iso"))}</label></div>
          <div class="dlg-row"><span>${esc(t("pcb.tool"))}</span><select id="pcb-iso-tool" class="prop-input" style="width:170px;">${optHtml(tools.iso)}</select></div>
          ${num("pcb-iso-depth", "pcb.isoDepth", "mm", "0.01", "pcb.isoDepthTip")}${num("pcb-passes", "pcb.passes", "", "1", "pcb.passesTip")}${num("pcb-overlap", "pcb.overlap", "%", "5")}
          <div class="dlg-hint" id="pcb-width"></div>
          <div class="c3d-sec"><label class="eng-ck"><input type="checkbox" id="pcb-drill-on"> ${esc(t("pcb.drill"))}</label></div>
          ${num("pcb-drill-more", "pcb.more", "mm", "0.1", "pcb.moreTip")}
          <div id="pcb-holes"></div>
          <div class="c3d-sec"><label class="eng-ck"><input type="checkbox" id="pcb-out-on"> ${esc(t("pcb.outline"))}</label></div>
          <div class="dlg-row"><span>${esc(t("pcb.tool"))}</span><select id="pcb-out-tool" class="prop-input" style="width:170px;">${optHtml(tools.out)}</select></div>
          ${num("pcb-out-more", "pcb.more", "mm", "0.1", "pcb.moreTip")}
          <label class="eng-ck"><input type="checkbox" id="pcb-tabs"> ${esc(t("pcb.tabs"))}</label>
        </div>
        <div>
          <canvas id="pcb-cv" style="width:100%;height:min(56vh,560px);display:block;border-radius:6px;cursor:grab;touch-action:none;"></canvas>
          <div class="dlg-hint" id="pcb-info"></div>
          <div class="dlg-hint" id="pcb-warn" style="color:var(--lt-amber, #ffb454);white-space:pre-line;"></div>
        </div>
      </div>
      <div class="dlg-buttons">
        <button id="pcb-ok" class="btn-primary">${esc(t("pcb.insert"))}</button>
        <button id="pcb-close" class="btn-secondary" style="margin-left:auto;">${esc(t("dlg.cancel"))}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);

  for (const [id] of NUMS) {
    $(id).addEventListener("input", () => ctl.num(id, $(id).value));
    $(id).addEventListener("change", () => { $(id).blur(); ctl.changed(); });
  }
  for (const [id] of CHECKS) $(id).addEventListener("change", () => ctl.check(id, $(id).checked));
  $<HTMLSelectElement>("pcb-side").addEventListener("change", () => ctl.side($<HTMLSelectElement>("pcb-side").value));
  $<HTMLSelectElement>("pcb-iso-tool").addEventListener("change", () => ctl.isoTool($<HTMLSelectElement>("pcb-iso-tool").value));
  $<HTMLSelectElement>("pcb-out-tool").addEventListener("change", () => ctl.outTool($<HTMLSelectElement>("pcb-out-tool").value));
  ov.addEventListener("change", e => {
    const el = e.target as HTMLSelectElement;
    if (el.dataset.file !== undefined) ctl.role(+el.dataset.file, el.value);
    if (el.dataset.hole !== undefined) ctl.hole(+el.dataset.hole, el.value);
  });
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") ctl.close(); });
  $<HTMLButtonElement>("pcb-close").onclick = ctl.close;
  $<HTMLButtonElement>("pcb-ok").onclick = ctl.ok;
  ctl.start();
}

/** Rust-Fenster (Schalter „Rust“): Rust zeichnet das Formular, Rechnen und Canvas bleiben hier */
function showRust(ui: any, first: PcbFile[], log: (s: string) => void, redraw: () => void) {
  document.getElementById("pcb-overlay")?.remove();
  let cb: ((json: string) => void) | null = null;
  let open = true;
  const tell = (m: object) => cb?.(JSON.stringify(m));
  const ctl = pcbCtl(first, log, redraw, {
    files: rows => tell({ files: rows }),
    holes: rows => tell({ holes: rows }),
    width: text => tell({ width: text }),
    status: s => tell({ status: s }),
    canvas: () => document.querySelector<HTMLCanvasElement>("#pcb-overlay #pcb-cv"),
    alive: () => open,
    remove: () => { open = false; ui.close_pcb(); },
  });
  const texts = Object.fromEntries([...keysWithPrefix("pcb."), "c3d.posX", "c3d.posY", "dlg.cancel"].map(k => [k, t(k)]));
  ui.open_pcb(JSON.stringify(texts), JSON.stringify(ctl.tools()), {
    bind: (f: (json: string) => void) => { cb = f; },
    start: () => ctl.start(),
    num: ctl.num, changed: ctl.changed, check: ctl.check, side: ctl.side, isoTool: ctl.isoTool, outTool: ctl.outTool,
    role: ctl.role, hole: ctl.hole, ok: ctl.ok, close: ctl.close,
  });
}
