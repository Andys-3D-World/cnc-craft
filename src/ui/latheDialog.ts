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
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";
import { smallStart } from "../rustSmallPaint";

const esc = (s: string) => s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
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
  const ui = options.rust2d ? await loadRustUi() : null;
  out = ui?.open_lathe && options.rust2d ? latheRust(ui, ctl) : latheTs(ctl);
  show3d();
  drawOps(); drawTools(); refresh();
}

type OpRow = { on: boolean; label: string; tools: { id: string; label: string; sel: boolean }[]; cells: { label: string; val: number; step: string; w: number }[]; info: string; del: boolean };
type ToolRow = { num: { label: string; val: number; step: string; w: number }; name: string; type: string; hand: string | null; cells: { label: string; val: number; step: string; w: number }[]; del: boolean };
/** Was das Fenster anzeigt – im bisherigen Fenster das DOM, im Rust-Fenster eine Meldung an Rust */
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
const PICKS = ["axis", "spindle", "dir", "xMode", "xSign", "material", "post"];

/** Rust-Fenster (Schalter „Rust“): Rust zeichnet Formular und Listen, Rechnen, Bilder, Laden und Speichern bleiben hier */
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

function latheTs(ctl: LCtl): LOut {
  const s = latheSettings, j = s.job;
  const num = (id: string, label: string, val: number, unit = "mm", step = "0.1", tipKey = "") =>
    `<div class="dlg-row"${tipKey ? ` data-tip="${esc(t(tipKey))}"` : ""}><span>${esc(t(label))}</span><span class="dlg-num"><input id="lt-${id}" type="number" step="${step}" class="prop-input" value="${val}"><em>${unit}</em></span></div>`;
  const sel = (id: string, label: string, val: string, opts: [string, string][], tipKey = "") =>
    `<div class="dlg-row"${tipKey ? ` data-tip="${esc(t(tipKey))}"` : ""}><span>${esc(t(label))}</span><select id="lt-${id}" class="prop-input" style="width:150px;">${opts.map(([v, l]) => `<option value="${v}"${v === val ? " selected" : ""}>${esc(l)}</option>`).join("")}</select></div>`;
  const ov = document.createElement("div");
  ov.id = "lathe-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" data-unit-scope="none" style="width:min(1180px, calc(100vw - 32px));max-height:calc(100vh - 24px);overflow:auto;">
      <h3>🔩 ${esc(t("lathe.title"))}</h3>
      <div class="dlg-hint">${esc(t("lathe.intro"))}</div>
      <div class="c3d-grid" style="grid-template-columns:340px 1fr;">
        <div class="c3d-form">
          <div class="c3d-sec">${esc(t("lathe.stock"))}</div>
          ${num("stockD", "lathe.stockD", j.stockD)}${num("stickOut", "lathe.stickOut", j.stickOut, "mm", "1", "lathe.stickOutTip")}${num("faceAllow", "lathe.faceAllow", j.faceAllow, "mm", "0.1", "lathe.faceAllowTip")}${num("margin", "lathe.margin", j.margin, "mm", "0.5", "lathe.marginTip")}
          ${sel("axis", "lathe.axis", s.axis, [["bottom", t("lathe.axis.bottom")], ["middle", t("lathe.axis.middle")], ["zero", t("lathe.axis.zero")]], "lathe.axisTip")}
          <label class="dlg-row" style="cursor:pointer;"><span>${esc(t("lathe.tail"))}</span><input type="checkbox" id="lt-tailOn"${j.tailOn ? " checked" : ""}></label>
          <div id="lt-tailbox">${num("tailD", "lathe.tailD", j.tailD)}${num("tailZ", "lathe.tailZ", j.tailZ, "mm", "0.5", "lathe.tailZTip")}</div>
          <div class="c3d-sec">${esc(t("lathe.spindle"))}</div>
          ${sel("material", "lathe.material", s.material, LATHE_MATERIALS.map(m => [m.id, t("lathe.mat." + m.id)]))}
          ${num("vc", "lathe.vc", j.vc, "m/min", "5", "lathe.vcTip")}${num("maxRpm", "lathe.maxRpm", j.maxRpm, "1/min", "50", "lathe.maxRpmTip")}${num("watt", "lathe.watt", s.watt, "W", "50", "lathe.wattTip")}
          ${sel("spindle", "lathe.spindleMode", s.out.spindle, [["auto", t("lathe.spindle.auto")], ["m8", t("lathe.spindle.m8")], ["hand", t("lathe.spindle.hand")]], "lathe.spindleTip")}
          ${sel("dir", "lathe.dir", s.out.dir, [["M3", t("lathe.dir.M3")], ["M4", t("lathe.dir.M4")]], "lathe.dirTip")}
          <div class="c3d-sec">${esc(t("lathe.machine"))}</div>
          ${sel("xMode", "lathe.xMode", s.out.xMode, [["radius", t("lathe.x.radius")], ["dia", t("lathe.x.dia")], ["g8", t("lathe.x.g8")], ["g7", t("lathe.x.g7")]], "lathe.xModeTip")}
          ${sel("post", "lathe.post", s.post, [["front", t("lathe.post.front")], ["rear", t("lathe.post.rear")]], "lathe.postTip")}
          ${sel("xSign", "lathe.xSign", String(s.out.xSign), [["1", t("lathe.xSign.out")], ["-1", t("lathe.xSign.in")]], "lathe.xSignTip")}
          ${num("safeX", "lathe.safeX", j.safeX)}${num("safeZ", "lathe.safeZ", j.safeZ)}${num("clear", "lathe.clear", j.clear, "mm", "0.1")}
          <div class="c3d-sec">${esc(t("lathe.allow"))}</div>
          ${num("allowX", "lathe.allowX", j.allowX, "mm", "0.05")}${num("allowZ", "lathe.allowZ", j.allowZ, "mm", "0.05")}
        </div>
        <div style="min-width:0;">
          <div style="display:flex;gap:6px;align-items:center;margin-bottom:6px;font-size:0.78rem;"><span class="sim-seg"><button type="button" class="sim-btn" id="lt-2d">2D</button><button type="button" class="sim-btn" id="lt-3d">3D</button></span><label style="display:flex;gap:5px;align-items:center;cursor:pointer;" id="lt-cutrow"><input type="checkbox" id="lt-cut" style="width:auto;"> ${esc(t("sim.latheCut"))}</label></div>
          <canvas id="lt-cv" width="1100" height="430" style="width:100%;border-radius:6px;display:block;background:#16161c;"></canvas>
          <canvas id="lt-gl" style="width:100%;aspect-ratio:1100/430;border-radius:6px;display:none;cursor:grab;"></canvas>
          <div style="display:flex;gap:8px;align-items:center;margin-top:6px;"><button id="lt-play" class="btn-secondary btn-compact" aria-label="${esc(t("lathe.play"))}">▶</button><input id="lt-pos" type="range" min="0" max="1" step="1" style="flex:1;min-width:0;"><small id="lt-state" style="width:210px;text-align:right;color:var(--text-muted);"></small></div>
          <div class="dlg-hint" id="lt-msg" style="white-space:pre-line;"></div>
          <div class="c3d-sec">${esc(t("lathe.ops"))}</div>
          <div id="lt-ops" style="display:flex;flex-direction:column;gap:4px;"></div>
          <button id="lt-addgroove" class="btn-secondary btn-compact" style="margin-top:4px;">＋ ${esc(t("lathe.op.groove"))}</button>
          <details style="margin-top:8px;"><summary class="c3d-sec" style="cursor:pointer;">${esc(t("lathe.tools"))}</summary>
            <div class="dlg-hint">${esc(t("lathe.toolsHint"))}</div>
            <div id="lt-tools" style="display:flex;flex-direction:column;gap:4px;"></div>
            <div style="display:flex;gap:6px;margin-top:4px;">${(["turn", "groove", "drill"] as const).map(k => `<button class="btn-secondary btn-compact lt-addtool" data-k="${k}">＋ ${esc(t("lathe.type." + k))}</button>`).join("")}</div>
          </details>
        </div>
      </div>
      <div class="dlg-buttons">
        <button id="lt-close" class="btn-secondary">${esc(t("dlg.close"))}</button>
        <button id="lt-save" class="btn-secondary" style="margin-left:auto;">💾 ${esc(t("c3d.save"))}</button>
        <button id="lt-load" class="btn-primary">${esc(t("c3d.load"))}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = <E extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector("#lt-" + id) as E;
  for (const k of FIELDS) {
    $(k).addEventListener("input", () => ctl.field(k, $(k).value));
    $(k).addEventListener("change", () => ctl.fieldDone(k));
  }
  $("watt").addEventListener("input", () => ctl.watt($("watt").value));
  $("tailOn").addEventListener("change", () => ctl.tailOn($("tailOn").checked));
  for (const id of PICKS) $<HTMLSelectElement>(id).addEventListener("change", () => ctl.pick(id, $<HTMLSelectElement>(id).value));
  $("pos").addEventListener("input", () => ctl.pos($("pos").value));
  $<HTMLButtonElement>("play").onclick = ctl.play;
  $<HTMLButtonElement>("load").onclick = ctl.load;
  $<HTMLButtonElement>("save").onclick = () => void ctl.save();
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") ctl.close(); });
  $<HTMLButtonElement>("close").onclick = ctl.close;
  for (const [id, on] of [["2d", false], ["3d", true]] as const) $<HTMLButtonElement>(id).onclick = () => ctl.view(on);
  $("cut").addEventListener("change", () => ctl.cut($("cut").checked));
  ov.querySelectorAll<HTMLButtonElement>(".lt-addtool").forEach(b => b.onclick = () => ctl.addTool(b.dataset.k as LatheTool["type"]));
  $<HTMLButtonElement>("addgroove").onclick = ctl.addGroove;
  const cellEl = (c: { label: string; val: number; step: string; w: number }, on: (raw: string) => void) => {
    const l = document.createElement("label"); l.style.cssText = "display:flex;gap:4px;align-items:center;font-size:0.74rem;color:var(--text-muted);";
    const i = document.createElement("input"); i.type = "number"; i.step = c.step; i.className = "prop-input"; i.style.width = c.w + "px"; i.value = String(c.val);
    i.addEventListener("input", () => on(i.value));
    l.append(c.label, i); return l;
  };
  const delBtn = (on: () => void) => { const d = document.createElement("button"); d.type = "button"; d.className = "btn-secondary btn-compact"; d.textContent = "✕"; d.setAttribute("aria-label", t("lathe.remove")); d.onclick = on; return d; };
  return {
    alive: () => ov.isConnected,
    cv: () => $<HTMLCanvasElement>("cv"),
    gl: () => $<HTMLCanvasElement>("gl"),
    msg: (text, color) => { $<HTMLElement>("msg").textContent = text; $<HTMLElement>("msg").style.color = color; },
    btns: ok => { $<HTMLButtonElement>("load").disabled = !ok; $<HTMLButtonElement>("save").disabled = !ok; },
    pos: (max, value) => { if (max !== null) $("pos").max = String(max); $("pos").value = String(value); },
    tail: show => { $<HTMLElement>("tailbox").style.display = show ? "" : "none"; },
    invalid: (k, on) => { $(k).classList.toggle("dlg-invalid", on); },
    val: (k, v) => { $(k).value = v; },
    state: text => { $<HTMLElement>("state").textContent = text; },
    play: text => { $<HTMLButtonElement>("play").textContent = text; },
    view: on3d => {
      $<HTMLElement>("2d").classList.toggle("active", !on3d); $<HTMLElement>("3d").classList.toggle("active", on3d);
      $<HTMLElement>("cv").style.display = on3d ? "none" : "block"; $<HTMLElement>("gl").style.display = on3d ? "block" : "none"; $<HTMLElement>("cutrow").style.display = on3d ? "flex" : "none";
    },
    ops: rows => {
      const box = $<HTMLElement>("ops"); box.textContent = "";
      rows.forEach((o, i) => {
        const r = document.createElement("div"); r.style.cssText = "display:flex;gap:8px;align-items:center;flex-wrap:wrap;";
        const l = document.createElement("label"); l.style.cssText = "display:flex;gap:6px;align-items:center;width:150px;cursor:pointer;";
        const c = document.createElement("input"); c.type = "checkbox"; c.checked = o.on; c.onchange = () => ctl.opOn(i, c.checked);
        l.append(c, o.label);
        const se = document.createElement("select"); se.className = "prop-input"; se.style.width = "170px"; se.setAttribute("aria-label", t("lathe.tools"));
        for (const x of o.tools) { const op = document.createElement("option"); op.value = x.id; op.textContent = x.label; op.selected = x.sel; se.append(op); }
        se.onchange = () => ctl.opTool(i, se.value);
        r.append(l, se);
        o.cells.forEach((x, ci) => r.append(cellEl(x, raw => ctl.opCell(i, ci, raw))));
        const inf = document.createElement("small"); inf.style.color = "var(--text-muted)";
        if (o.info) inf.textContent = o.info;
        r.append(inf);
        if (o.del) r.append(delBtn(() => ctl.opDel(i)));
        box.append(r);
      });
    },
    tools: rows => {
      const box = $<HTMLElement>("tools"); box.textContent = "";
      rows.forEach((x, i) => {
        const r = document.createElement("div"); r.style.cssText = "display:flex;gap:6px;align-items:center;flex-wrap:wrap;border-top:1px solid var(--border-color);padding-top:4px;";
        const nm = document.createElement("input"); nm.type = "text"; nm.className = "prop-input"; nm.style.width = "130px"; nm.value = x.name; nm.maxLength = 60; nm.setAttribute("aria-label", t("lathe.toolName")); nm.oninput = () => ctl.toolName(i, nm.value);
        const ty = document.createElement("small"); ty.style.width = "62px"; ty.textContent = x.type;
        r.append(cellEl(x.num, raw => ctl.toolCell(i, 0, raw)), nm, ty);
        if (x.hand !== null) {
          const h = document.createElement("select"); h.className = "prop-input"; h.style.width = "96px"; h.setAttribute("aria-label", t("lathe.hand"));
          for (const k of ["R", "L", "N"] as const) { const op = document.createElement("option"); op.value = k; op.textContent = t("lathe.hand." + k); op.selected = x.hand === k; h.append(op); }
          h.onchange = () => ctl.toolHand(i, h.value);
          r.append(h);
        }
        x.cells.forEach((c, ci) => r.append(cellEl(c, raw => ctl.toolCell(i, ci + 1, raw))));
        if (x.del) r.append(delBtn(() => ctl.toolDel(i)));
        box.append(r);
      });
    },
    remove: () => ov.remove(),
  };
}
