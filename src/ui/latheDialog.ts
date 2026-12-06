/**
 * DREHEN: Rohteil, Spindel, Bearbeitungen und Werkzeuge einstellen, mit Schnitt-Vorschau und Materialabtrag.
 * Gerechnet wird in Rust (lathe.rs, im Fenster als WebAssembly). „Als Auftrag laden“ lädt nur – gestartet wird nie von selbst.
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, keysWithPrefix } from "../i18n/i18n";
import { state } from "../main";
import { isLathe } from "../machineMode";
import { loadGcodeFromText } from "../machineStream";
import { issueTexts, latheGcodeFromDesign, latheSettings, latheTools, planFromDesign, saveLathe, setLatheSettings, setLatheTools } from "../lathe/latheJob";
import { LatheView, latheScene } from "../lathe/latheView";
import { planMoves } from "../lathe/latheSim";
import { LATHE_MATERIALS, powerW, rpmFor, type LatheOp, type LathePlan, type LatheTool } from "../lathe/turn";
import { latheToolForRust } from "../lathe/latheRust";
import { rustNow } from "../wasm/rustNow";
import { loadRustUi } from "../rustUi";
import { smallStart } from "../rustSmallPaint";

const WANT: Record<LatheOp["kind"], LatheTool["type"]> = { face: "turn", rough: "turn", finish: "turn", drill: "drill", groove: "groove", part: "groove" };

export async function openLatheDialog(log: (s: string) => void, onClose?: () => void) {
  if (!isLathe()) { log(t("lathe.onlyLathe")); return; }
  document.getElementById("lathe-overlay")?.remove();
  const s = latheSettings, j = s.job;
  // eslint-disable-next-line prefer-const
  let out: LOut;
  let plan: LathePlan = planFromDesign(state.shapes), fresh = true;
  let pos = 0, playing = 0;
  const total = () => plan.runs.reduce((n, r) => n + r.moves.length, 0);

  // ---------------- Material nach den ersten n Fahrten ----------------
  let cache: { n: number; S: Float64Array; drill: { d: number; z: number }; tip: { z: number; r: number; tool: LatheTool } | null; op: number } | null = null;
  // den Abtrag rechnet nur Rust (lathe.rs material_state, als WebAssembly) – vom letzten Stand aus weiter, wie früher hier
  const stateAt = (n: number) => {
    if (!cache || cache.n > n) cache = { n: 0, S: plan.stock.slice(), drill: { d: 0, z: 0 }, tip: null, op: -1 };
    const c = cache;
    if (n <= c.n) return c;
    const job = {
      z0: plan.grid.z0, h: plan.grid.h, n: plan.grid.n, s: Array.from(c.S, v => (Number.isFinite(v) ? v : null)), drill: [c.drill.d, c.drill.z],
      from: c.n, to: n, startZ: j.faceAllow + j.safeZ, startR: j.stockD / 2 + j.safeX,
      runs: plan.runs.map(r => ({ tool: latheToolForRust(r.tool), moves: r.moves.map(m => ({ rapid: m.rapid, z: m.z, r: m.r })) })),
    };
    const r = rustNow<{ s: (number | null)[]; drill: { d: number; z: number }; tip: { z: number; r: number; run: number } | null; n: number }>("lathe_state", { job });
    if (!r || !Array.isArray(r.s) || r.s.length !== c.S.length) { console.warn("lathe preview: no answer from Rust (WebAssembly)"); return c; }
    c.S = Float64Array.from(r.s, v => (v === null ? NaN : v));
    c.drill = r.drill;
    if (r.tip) { const run = plan.runs[r.tip.run]; c.tip = { z: r.tip.z, r: r.tip.r, tool: run.tool }; c.op = j.ops.indexOf(run.op); }
    c.n = r.n;
    return c;
  };

  // ---------------- 3D ----------------
  const KEY3D = "cnc_craft_lathe_3d";
  let v3: LatheView | null = null, on3d = false, scene: LathePlan | null = null;
  try { on3d = localStorage.getItem(KEY3D) === "1"; } catch { /* egal */ }
  const show3d = () => {
    out.view(on3d);
    if (on3d && !v3) { v3 = new LatheView(out.gl()); if (!v3.ok) { on3d = false; log(t("sim.noGlMaterial")); show3d(); } }
  };
  const draw3d = () => {
    if (!v3) return;
    if (scene !== plan) { const keepView = scene !== null; scene = plan; v3.setScene(latheScene(s, planMoves(plan, s)), keepView); }
    // gleiche Zählung wie der Regler: nach pos Fahrten
    v3.setProgress(pos >= total() ? -1 : Math.max(0, pos - 1), pos >= total() ? 0 : pos ? 1 : 0);
  };
  const draw = () => {
    if (on3d) draw3d();
    // Schalter „Rust“: über die gemeinsame Rust-Fläche (rustSmallPaint.ts), sonst wie bisher
    const cv = out.cv(), sm = smallStart(cv, 1, draw), ctx = sm.ctx, R = j.stockD / 2, zL = -j.stickOut - 14, zR = j.faceAllow + j.safeZ + 4;
    ctx.clearRect(0, 0, cv.width, cv.height);
    const k = Math.min((cv.width - 30) / (zR - zL), (cv.height - 20) / (2 * (R + j.safeX + 4))), X = (z: number) => 15 + (z - zL) * k + Math.max(0, cv.width - 30 - (zR - zL) * k) / 2, Y = (r: number) => cv.height / 2 - r * k;
    // Futter
    ctx.fillStyle = "#4a4a55"; ctx.fillRect(X(zL), Y(R + 8), X(-j.stickOut) - X(zL), (2 * R + 16) * k);
    ctx.fillStyle = "rgba(255,80,80,0.12)"; ctx.fillRect(X(-j.stickOut), Y(R + j.safeX), j.margin * k, 2 * (R + j.safeX) * k);
    const c = stateAt(pos), g = plan.grid, S = c.S;
    const area = (arr: Float64Array, fill: string) => {
      ctx.fillStyle = fill; ctx.beginPath();
      let on = false;
      const step = Math.max(1, Math.floor(0.4 / k / g.h));
      const seg: [number, number][] = [];
      const flush = () => { if (seg.length > 1) { ctx.moveTo(X(seg[0][0]), Y(0)); for (const [z, r] of seg) ctx.lineTo(X(z), Y(r)); ctx.lineTo(X(seg[seg.length - 1][0]), Y(0)); for (let q = seg.length - 1; q >= 0; q--) ctx.lineTo(X(seg[q][0]), Y(-seg[q][1])); ctx.closePath(); } seg.length = 0; };
      for (let i = 0; i < g.n; i += step) { let m = -1; for (let q = i; q < Math.min(g.n, i + step); q++) if (arr[q] > m) m = arr[q]; if (m > 0.005) { on = true; seg.push([g.z0 + i * g.h, m]); } else if (on) { flush(); on = false; } }
      flush(); ctx.fill();
    };
    area(S, "#8f9bb0");
    // Kontur und was noch darüber steht
    ctx.strokeStyle = "#34d17b"; ctx.lineWidth = 2; ctx.beginPath();
    for (const sg of [1, -1]) { let on = false; for (let i = 0; i < g.n; i++) { const z = g.z0 + i * g.h; if (z < -plan.partLen - 1e-6 || plan.profile[i] < 0) { on = false; continue; } if (on) ctx.lineTo(X(z), Y(sg * plan.profile[i])); else ctx.moveTo(X(z), Y(sg * plan.profile[i])); on = true; } }
    ctx.stroke();
    if (c.drill.d) { ctx.fillStyle = "#16161c"; ctx.fillRect(X(c.drill.z), Y(c.drill.d / 2), X(j.faceAllow) - X(c.drill.z), c.drill.d * k); }
    // Bahnen
    let n = 0;
    for (const run of plan.runs) { let a = { z: j.faceAllow + j.safeZ, r: R + j.safeX }; for (const m of run.moves) { if (n++ >= pos && pos > 0) break; ctx.strokeStyle = m.rapid ? "rgba(255,170,60,0.35)" : "rgba(54,179,255,0.75)"; ctx.lineWidth = 1; ctx.beginPath(); ctx.moveTo(X(a.z), Y(a.r)); ctx.lineTo(X(m.z), Y(m.r)); ctx.stroke(); a = { z: m.z, r: m.r }; } }
    ctx.strokeStyle = "rgba(255,255,255,0.4)"; ctx.setLineDash([12, 5, 3, 5]); ctx.beginPath(); ctx.moveTo(X(zL), Y(0)); ctx.lineTo(X(zR), Y(0)); ctx.stroke(); ctx.setLineDash([]);
    if (j.tailOn) { ctx.fillStyle = "rgba(255,80,80,0.5)"; ctx.fillRect(X(j.tailZ), Y(j.tailD / 2), Math.max(8, X(zR) - X(j.tailZ)), j.tailD * k); }
    if (c.tip && pos < total()) {
      ctx.fillStyle = "#ffd23c"; ctx.beginPath(); const tz = c.tip.z, tr = c.tip.r, tl = c.tip.tool, w = tl.type === "groove" ? tl.width : tl.type === "drill" ? tl.dia : Math.max(1.5, tl.nose * 2);
      if (tl.type === "drill") { ctx.rect(X(tz), Y(w / 2), 14 * k, w * k); }
      else if (tl.type === "groove") ctx.rect(X(tz), Y(tr) - 12 * k, w * k, 12 * k);
      else { const d = tl.hand === "L" ? -1 : 1; ctx.moveTo(X(tz), Y(tr)); ctx.lineTo(X(tz), Y(tr) - 8 * k); ctx.lineTo(X(tz + d * 7), Y(tr) - 8 * k); ctx.lineTo(X(tz + d * w), Y(tr)); }
      ctx.fill();
    }
    sm.end();
    out.state(c.op >= 0 && pos < total() ? t("lathe.op." + j.ops[c.op].kind) : t("lathe.time", { m: Math.max(1, Math.round(plan.seconds / 60)) }));
  };

  const refresh = () => {
    plan = planFromDesign(state.shapes); cache = null; fresh = true;
    const m = issueTexts(plan), n = total();
    const ops = j.ops.filter(o => o.on && o.kind === "rough").map(o => latheTools.find(x => x.id === o.tool)).filter(x => x) as LatheTool[];
    const kc = LATHE_MATERIALS.find(x => x.id === s.material)?.kc ?? 2000;
    for (const x of ops) { const p = powerW(j.vc * x.vcPct / 100, x.ap, x.feed, kc); if (p > s.watt * 0.6) m.soft.push(t("lathe.power", { p: Math.round(p), w: s.watt })); }
    out.msg([...m.hard.map(x => "⛔ " + x), ...m.soft.map(x => "⚠ " + x)].join("\n"), m.hard.length ? "var(--lt-red, #ff6b6b)" : "var(--lt-amber, #ffb454)");
    const ok = !m.hard.length && plan.runs.length > 0;
    out.btns(ok);
    pos = n; out.pos(Math.max(1, n), n);
    out.tail(j.tailOn);
    draw();
  };
  let timer = 0;
  const later = () => { fresh = false; out.btns(false); saveLathe(); clearTimeout(timer); timer = window.setTimeout(() => { if (out.alive()) refresh(); }, 200); };

  // ---------------- Bearbeitungen ----------------
  /** Zahlenfeld in einer Zeile: was es zeigt und was eine gültige Eingabe ändert */
  type Cell = { label: string; val: number; step: string; w: number; set: (v: number) => void; lo: number; hi: number };
  const cell = (label: string, val: number, set: (v: number) => void, lo: number, hi: number, step = "0.1", w = 62): Cell => ({ label, val, step, w, set, lo, hi });
  const cellIn = (c: Cell | undefined, raw: string) => { if (!c) return; const v = parseFloat(raw); if (Number.isFinite(v) && v >= c.lo && v <= c.hi) { c.set(v); later(); } };
  let opCells: Cell[][] = [], toolCells: Cell[][] = [];
  // Name und Schneidrichtung je Werkzeug: wie bisher an der Liste, die gezeichnet wurde
  let toolSets: { name: (v: string) => void; hand: (v: string) => void; del: () => void }[] = [];
  const drawOps = () => {
    opCells = [];
    out.ops(j.ops.map(o => {
      const tools = latheTools.filter(x => x.type === WANT[o.kind]);
      if (!tools.some(x => x.id === o.tool) && tools.length) { o.tool = tools[0].id; }
      const cells: Cell[] = [];
      const x = latheTools.find(q => q.id === o.tool);
      if (o.kind === "drill") cells.push(cell(t("lathe.depth"), o.depth ?? 10, v => { o.depth = v; }, 0.1, 1000));
      if (o.kind === "groove") cells.push(cell("Z", o.z ?? -10, v => { o.z = v; }, -3000, 0), cell(t("lathe.width"), o.width ?? 2, v => { o.width = v; }, 0.1, 500), cell("Ø", o.d ?? 10, v => { o.d = v; }, 0, 1000));
      if (o.kind === "part") cells.push(cell(t("lathe.partD"), o.d ?? 0, v => { o.d = v; }, 0, 1000));
      opCells.push(cells);
      return {
        on: o.on, label: t("lathe.op." + o.kind), tools: tools.map(q => ({ id: q.id, label: `T${q.num} ${q.name}`, sel: q.id === o.tool })), cells,
        info: x ? t("lathe.opInfo", { n: rpmFor(j.vc * x.vcPct / 100, o.kind === "drill" ? x.dia : j.stockD, j.maxRpm), f: x.feed, a: x.ap }) : "",
        del: o.kind === "groove" && j.ops.filter(q => q.kind === "groove").length > 1,
      };
    }));
  };
  // ---------------- Werkzeuge ----------------
  const drawTools = () => {
    const list = latheTools;
    const keep = () => { setLatheTools(list); later(); };
    toolCells = [];
    toolSets = list.map((x, i) => ({ name: (v: string) => { x.name = v; keep(); }, hand: (v: string) => { x.hand = v as any; keep(); }, del: () => { setLatheTools(list.filter((_, q) => q !== i)); drawTools(); drawOps(); later(); } }));
    out.tools(list.map(x => {
      const cells: Cell[] = [cell("T", x.num, v => { x.num = Math.round(v); keep(); }, 0, 999, "1", 44)];
      const more: Cell[] = [];
      if (x.type === "turn") more.push(cell("R", x.nose, v => { x.nose = v; keep(); }, 0, 10, "0.1", 48), cell(t("lathe.kappa"), x.kappa, v => { x.kappa = v; keep(); }, 30, 117, "1", 52), cell(t("lathe.eps"), x.eps, v => { x.eps = v; keep(); }, 10, 120, "1", 52));
      if (x.type === "groove") more.push(cell(t("lathe.width"), x.width, v => { x.width = v; keep(); }, 0.3, 20));
      if (x.type === "drill") more.push(cell("Ø", x.dia, v => { x.dia = v; keep(); }, 0.3, 100));
      more.push(cell("ap", x.ap, v => { x.ap = v; keep(); }, 0.01, 20, "0.05", 54), cell(t("lathe.feedRev"), x.feed, v => { x.feed = v; keep(); }, 0.001, 2, "0.01", 58), cell("vc %", x.vcPct, v => { x.vcPct = v; keep(); }, 1, 500, "5", 54));
      toolCells.push([...cells, ...more]);
      return { num: cells[0], name: x.name, type: t("lathe.type." + x.type), hand: x.type === "turn" ? x.hand : null, cells: more, del: list.length > 1 };
    }));
  };

  // ---------------- Felder ----------------
  const LIM: Record<string, [number, number]> = { stockD: [1, 1000], stickOut: [1, 3000], faceAllow: [0, 20], margin: [0.5, 50], tailD: [0, 500], tailZ: [-3000, 200], vc: [1, 1000], maxRpm: [10, 10000], safeX: [1, 100], safeZ: [1, 200], clear: [0.1, 5], allowX: [0, 3], allowZ: [0, 3] };
  const stop = () => { clearInterval(playing); playing = 0; out.play("▶"); };
  // das Programm selbst rechnet Rust (lathe.rs) – dieselben Einstellungen wie die Ansicht; kann Rust nicht, steht der Grund im Protokoll
  const rustGcode = (): string | null => { const r = latheGcodeFromDesign(state.shapes); if (!r.gcode) log(r.warnings[0] ?? t("lathe.nothing")); return r.gcode; };
  const close = () => { stop(); clearTimeout(timer); v3?.destroy(); setLatheSettings(latheSettings); out.remove(); window.dispatchEvent(new Event("cnc-lathe-changed")); onClose?.(); };
  /** Eingaben aus dem Fenster – für beide Fenster gleich */
  const ctl: LCtl = {
    field: (k, raw) => { const lim = LIM[k]; if (!lim) return; const [lo, hi] = lim, v = parseFloat(raw); out.invalid(k, !(v >= lo && v <= hi)); if (v >= lo && v <= hi) { (j as any)[k] = v; later(); } },
    fieldDone: k => { if (!LIM[k]) return; out.val(k, String((j as any)[k])); out.invalid(k, false); drawOps(); },
    watt: raw => { const v = parseFloat(raw); if (v >= 10 && v <= 50000) { s.watt = v; later(); } },
    tailOn: on => { j.tailOn = on; later(); },
    pick: (id, v) => {
      if (id === "axis") s.axis = v as any;
      else if (id === "spindle") s.out.spindle = v as any;
      else if (id === "dir") s.out.dir = v as any;
      else if (id === "xMode") s.out.xMode = v as any;
      else if (id === "xSign") s.out.xSign = v === "-1" ? -1 : 1;
      else if (id === "material") { s.material = v; j.vc = LATHE_MATERIALS.find(x => x.id === v)!.vc; out.val("vc", String(j.vc)); drawOps(); }
      else if (id === "post") s.post = v === "rear" ? "rear" : "front";
      else return;
      later();
    },
    pos: raw => { stop(); pos = parseInt(raw) || 0; draw(); },
    play: () => {
      if (playing) { stop(); return; }
      if (pos >= total()) pos = 0;
      out.play("⏸");
      const step = Math.max(1, Math.round(total() / 250));
      playing = window.setInterval(() => { if (!out.alive()) { clearInterval(playing); return; } pos = Math.min(total(), pos + step); out.pos(null, pos); draw(); if (pos >= total()) stop(); }, 60);
    },
    load: () => {
      if (!fresh || plan.issues.some(i => i.hard)) return;
      const text = rustGcode();
      if (text && loadGcodeFromText(text, t("lathe.title"), log)) log(t("lathe.loaded"));
    },
    save: async () => {
      if (!fresh || plan.issues.some(i => i.hard)) return;
      const text = rustGcode();
      if (!text) return;
      try { const p = await save({ title: t("rp.saveGcode"), defaultPath: "turning.gcode", filters: [{ name: t("stream.dlgFilter"), extensions: ["gcode", "nc", "ngc", "tap"] }] }); if (p) { await writeFile(p, new TextEncoder().encode(text)); log(t("gcw.saved", { p })); } }
      catch (e) { log(t("gcw.saveError", { e: String(e) })); }
    },
    close,
    view: on => { on3d = on; try { localStorage.setItem(KEY3D, on ? "1" : "0"); } catch { /* egal */ } show3d(); draw(); },
    cut: on => { if (v3) { v3.cut = on; v3.update(true); } },
    addTool: k => {
      const base = latheTools.find(x => x.type === k);
      let n = 1; while (latheTools.some(x => x.id === "l" + n)) n++;
      const num = Math.max(0, ...latheTools.map(x => x.num)) + 1;
      setLatheTools([...latheTools, { ...(base ?? { hand: "R" as const, nose: 0.4, kappa: 95, eps: 80, width: 2, dia: 5, ap: 0.5, feed: 0.05, vcPct: 50 }), id: "l" + n, num, type: k, name: t("lathe.type." + k) } as LatheTool]);
      drawTools(); drawOps(); later();
    },
    addGroove: () => { const i = j.ops.findIndex(o => o.kind === "part"); j.ops.splice(i, 0, { ...j.ops.find(o => o.kind === "groove")!, on: true }); drawOps(); later(); },
    opOn: (i, on) => { const o = j.ops[i]; if (o) { o.on = on; later(); } },
    opTool: (i, v) => { const o = j.ops[i]; if (o) { o.tool = v; drawOps(); later(); } },
    opCell: (i, c, raw) => cellIn(opCells[i]?.[c], raw),
    opDel: i => { j.ops.splice(i, 1); drawOps(); later(); },
    toolCell: (i, c, raw) => cellIn(toolCells[i]?.[c], raw),
    toolName: (i, v) => toolSets[i]?.name(v),
    toolHand: (i, v) => toolSets[i]?.hand(v),
    toolDel: i => toolSets[i]?.del(),
  };
  out = latheRust(await loadRustUi(), ctl);
  show3d();
  drawOps(); drawTools(); refresh();
}

type OpRow = { on: boolean; label: string; tools: { id: string; label: string; sel: boolean }[]; cells: { label: string; val: number; step: string; w: number }[]; info: string; del: boolean };
type ToolRow = { num: { label: string; val: number; step: string; w: number }; name: string; type: string; hand: string | null; cells: { label: string; val: number; step: string; w: number }[]; del: boolean };
/** Was das Fenster anzeigt – eine Meldung an Rust */
type LOut = {
  alive(): boolean;
  cv(): HTMLCanvasElement;
  gl(): HTMLCanvasElement;
  msg(text: string, color: string): void;
  /** Laden und Speichern frei */
  btns(ok: boolean): void;
  /** Regler: Ende (null: bleibt) und Stand */
  pos(max: number | null, value: number): void;
  tail(show: boolean): void;
  invalid(k: string, on: boolean): void;
  val(k: string, v: string): void;
  state(text: string): void;
  play(text: string): void;
  view(on3d: boolean): void;
  ops(rows: OpRow[]): void;
  tools(rows: ToolRow[]): void;
  remove(): void;
};
type LCtl = {
  field(k: string, raw: string): void; fieldDone(k: string): void; watt(raw: string): void; tailOn(on: boolean): void; pick(id: string, v: string): void;
  pos(raw: string): void; play(): void; load(): void; save(): Promise<void>; close(): void; view(on: boolean): void; cut(on: boolean): void;
  addTool(k: LatheTool["type"]): void; addGroove(): void;
  opOn(i: number, on: boolean): void; opTool(i: number, v: string): void; opCell(i: number, c: number, raw: string): void; opDel(i: number): void;
  toolCell(i: number, c: number, raw: string): void; toolName(i: number, v: string): void; toolHand(i: number, v: string): void; toolDel(i: number): void;
};
const FIELDS = ["stockD", "stickOut", "faceAllow", "margin", "tailD", "tailZ", "vc", "maxRpm", "safeX", "safeZ", "clear", "allowX", "allowZ"];

/** Rust zeichnet Formular und Listen, Rechnen, Bilder, Laden und Speichern bleiben hier */
function latheRust(ui: any, ctl: LCtl): LOut {
  const s = latheSettings, j = s.job;
  let cb: ((json: string) => void) | null = null, open = true;
  const tell = (m: object) => cb?.(JSON.stringify(m));
  const texts = Object.fromEntries([...keysWithPrefix("lathe."), "sim.latheCut", "dlg.close", "c3d.save", "c3d.load"].map(k => [k, t(k)]));
  const vals = Object.fromEntries([...FIELDS.map(k => [k, String((j as any)[k])]), ["watt", String(s.watt)]]);
  const sels = { axis: s.axis, material: s.material, spindle: s.out.spindle, dir: s.out.dir, xMode: s.out.xMode, post: s.post, xSign: String(s.out.xSign) };
  ui.open_lathe(JSON.stringify(texts), JSON.stringify({ vals, sels, tailOn: j.tailOn, materials: LATHE_MATERIALS.map(m => m.id) }), {
    bind: (f: (json: string) => void) => { cb = f; },
    field: ctl.field, fieldDone: ctl.fieldDone, watt: ctl.watt, tailOn: ctl.tailOn, pick: ctl.pick, pos: ctl.pos, play: ctl.play, load: ctl.load,
    save: () => void ctl.save(), close: ctl.close, view: ctl.view, cut: ctl.cut, addTool: ctl.addTool, addGroove: ctl.addGroove,
    opOn: ctl.opOn, opTool: ctl.opTool, opCell: ctl.opCell, opDel: ctl.opDel, toolCell: ctl.toolCell, toolName: ctl.toolName, toolHand: ctl.toolHand, toolDel: ctl.toolDel,
  });
  const strip = (rows: { cells: { label: string; val: number; step: string; w: number }[] }[]) => rows.map(r => ({ ...r, cells: r.cells.map(c => ({ label: c.label, val: String(c.val), step: c.step, w: c.w })) }));
  return {
    alive: () => open && !!document.getElementById("lathe-overlay"),
    cv: () => document.getElementById("lt-cv") as HTMLCanvasElement,
    gl: () => document.getElementById("lt-gl") as HTMLCanvasElement,
    msg: (text, color) => tell({ msg: [text, color] }),
    btns: ok => tell({ btns: ok }),
    pos: (max, value) => tell({ pos: [max === null ? null : String(max), String(value)] }),
    tail: show => tell({ tail: show }),
    invalid: (k, on) => tell({ invalid: [k, on] }),
    val: (k, v) => tell({ val: [k, v] }),
    state: text => tell({ state: text }),
    play: text => tell({ play: text }),
    view: on3d => tell({ view: on3d }),
    ops: rows => tell({ ops: strip(rows) }),
    tools: rows => tell({ tools: strip(rows).map((r, i) => ({ ...r, num: { ...rows[i].num, val: String(rows[i].num.val) } })) }),
    remove: () => { open = false; ui.close_lathe(); },
  };
}
