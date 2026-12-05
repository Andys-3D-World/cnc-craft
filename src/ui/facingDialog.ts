/**
 * ASSISTENT „Rohteil beidseitig planen“ (gegen Verzug durch innere Spannungen)
 *
 * Aus dem 3D-Fräsen aufrufbar (dort ist viel Materialabtrag üblich). Fläche, Tiefe je Seite und Werkzeug wählen,
 * „Als Auftrag laden“ – dann: Seite 1 fräsen, Platte wenden, Z neu nullen, denselben Auftrag noch einmal fräsen.
 * Die Bahn selbst entsteht in facing.ts. Mit dem Schalter „Rust“ zeichnet Rust das Fenster (src-ui/facew.rs), sonst entsteht
 * es hier als HTML – beide gleich; Rechnen, Merken und Laden bleiben hier.
 */
import { isLathe } from "../machineMode";
import { t, ascii, tMm } from "../i18n/i18n";
import { getTools, MillingTool, DEFAULT_PLUNGE, cutDiameter } from "../toolLibrary";
import { spindleCode } from "../spindleDir";
import { loadGcodeFromText } from "../machineStream";
import { facingPath, facingJsonOk, FacingParams } from "../facing";
import { rustNow } from "../wasm/rustNow";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_facing";
const SAFE_Z = 5.0; // wie cam.ts

function esc(s: string): string {
  return s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
}

export interface FacingStart {
  x0: number; y0: number; w: number; h: number;
  thick: number;      // Materialdicke vorher (mm), 0 = unbekannt
  height: number;     // Höhe des Modells (mm), 0 = unbekannt
  spoil?: boolean;    // Opferplatte planen (eine Seite, ganzes Bett) statt Rohteil beidseitig
  bed?: { w: number; h: number }; // Bettgröße: Fräsermitte bleibt darin (Nullpunkt links unten)
}

/** Werkzeug-Vorschlag: Planfräser, sonst der größte Schaft-/Torusfräser */
function pickTool(tools: MillingTool[]): MillingTool | null {
  const face = tools.filter(x => x.type === "facemill").sort((a, b) => b.diameter - a.diameter)[0];
  if (face) return face;
  return tools.filter(x => x.type === "endmill" || x.type === "bullnose").sort((a, b) => b.diameter - a.diameter)[0] || tools[0] || null;
}

const FACE_TEXTS = ["face.gcHead", "gc.tool", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.spindleOn", "gc.spinUp", "gc.spindleOff", "gc.park", "gc.end"];

/** G-Code für eine Seite (für beide Seiten derselbe) – aus Rust (src-wasm/facing.rs), sonst hier gerechnet */
export function facingGcode(p: FacingParams, tool: MillingTool, rpm: number): string | null {
  if (facingJsonOk(p) && Number.isFinite(tool.diameter) && Number.isFinite(rpm)) {
    const r = rustNow<{ g: string | null }>("facing_gcode", {
      p, texts: Object.fromEntries(FACE_TEXTS.map(k => [k, ascii(tMm(k))])), name: ascii(String(tool.name)), d: tool.diameter, rpm, spindle: spindleCode("M3"),
    });
    if (r && (r.g === null || typeof r.g === "string")) return r.g;
  }
  return facingGcodeTs(p, tool, rpm);
}

/** dieselbe Rechnung in TypeScript (Ersatz ohne WebAssembly) */
export function facingGcodeTs(p: FacingParams, tool: MillingTool, rpm: number): string | null {
  const res = facingPath(p);
  if (!res.lines.length) return null;
  const c = (key: string, v?: Record<string, string | number>) => `(${ascii(tMm(key, v))})`;
  return [
    c("face.gcHead", { d: p.depth, w: p.w, h: p.h }),
    c("gc.tool", { name: tool.name, d: tool.diameter.toFixed(1) }),
    `G21 ${c("gc.unitMm")}`, `G90 ${c("gc.absolute")}`, "G17",
    `G0 Z${SAFE_Z.toFixed(2)} ${c("gc.safeZ")}`,
    `${spindleCode("M3")} S${Math.round(rpm)} ${c("gc.spindleOn", { rpm: Math.round(rpm) })}`,
    `G4 P3 ${c("gc.spinUp")}`,
    ...res.lines,
    `M5 ${c("gc.spindleOff")}`,
    `G0 X0 Y0 ${c("gc.park")}`,
    `M30 ${c("gc.end")}`,
  ].join("\n") + "\n";
}

/**
 * @param start   Fläche und Dicke (aus dem 3D-Fräsen)
 * @param onDone  nach „Als Auftrag laden“: Abtrag je Seite (z. B. um die Materialdicke anzupassen)
 */
export async function openFacingDialog(start: FacingStart, log: (s: string) => void, onDone?: (depth: number) => void) {
  if (isLathe()) { log(t("deco.onlyMill")); return; }
  document.getElementById("face-overlay")?.remove();
  const tools = getTools();
  if (!tools.length) { log(t("face.noTool")); return; }
  const o = { depth: 0.5, toolId: pickTool(tools)!.id, stepZ: 0, over: 60, dir: "x" as "x" | "y", ...start };
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || "{}");
    if (s.depth > 0) o.depth = s.depth;
    if (s.over > 0) o.over = s.over;
    if (s.dir === "x" || s.dir === "y") o.dir = s.dir;
    if (tools.some(x => x.id === s.toolId)) o.toolId = s.toolId;
  } catch { /* egal */ }
  const tool = () => tools.find(x => x.id === o.toolId) || tools[0];
  o.stepZ = Math.min(o.depth, +(tool().stepZ || 1).toFixed(2));

  // Opferplatte: eigene Texte (face.spoil.*), sonst wie „beidseitig planen“
  const k = (key: string) => (start.spoil ? key.replace(/^face\./, "face.spoil.") : key);
  const row = (id: string, label: string, unit = "mm", step = "0.1", tip = ""): FRow => ({ id, label: t(label), unit, step, tip: tip ? t(tip) : "" });
  const spec: FSpec = {
    title: `🪵 ${t(k("face.title"))}`, intro: t(k("face.intro")),
    top: [row("face-x0", "c3d.posX"), row("face-y0", "c3d.posY"), row("face-w", "c3d.sizeX"), row("face-h", "c3d.sizeY"), row("face-depth", "face.depth", "mm", "0.1", "face.depthTip")],
    toolLabel: t("face.tool"), tools: tools.map(x => [x.id, `${x.name} · Ø${x.diameter} · ${t("tl.type." + x.type)}`]),
    mid: [row("face-stepz", "c3d.stepDown"), row("face-over", "face.over", "%", "5")],
    dirLabel: t("c3d.dir"), dirs: [["x", t("c3d.dirX")], ["y", t("c3d.dirY")]],
    steps: (start.spoil ? [1, 2, 3] : [1, 2, 3, 4]).map(i => t(k("face.step" + i))),
    load: t("c3d.load"), close: t("dlg.close"),
    vals: {}, tool: o.toolId, dir: o.dir,
  };
  const fields: [string, "x0" | "y0" | "w" | "h" | "depth" | "stepZ" | "over"][] =
    [["face-x0", "x0"], ["face-y0", "y0"], ["face-w", "w"], ["face-h", "h"], ["face-depth", "depth"], ["face-stepz", "stepZ"], ["face-over", "over"]];
  for (const [id, f] of fields) spec.vals[id] = String(+(+o[f]).toFixed(3));

  const params = (): FacingParams => {
    const tl = tool();
    return {
      x0: o.x0, y0: o.y0, w: o.w, h: o.h, depth: o.depth, stepZ: o.stepZ || o.depth, toolD: cutDiameter(tl),
      stepOver: o.over / 100, feed: tl.feedrate || 800, plunge: tl.plungeFeed ?? DEFAULT_PLUNGE, safeZ: SAFE_Z, dir: o.dir,
      bounds: start.bed ? { x0: 0, y0: 0, x1: start.bed.w, y1: start.bed.h } : undefined,
    };
  };
  // eslint-disable-next-line prefer-const
  let out: FOut;
  const refresh = () => {
    const p = params(), res = facingPath(p);
    const min = res.length / Math.max(1, p.feed);
    out.info(res.lines.length
      ? t(k("face.info"), { n: res.passes, r: res.rows, m: Math.max(1, Math.round(min)) })
        + (o.thick > 0 ? " " + t("face.after", { a: +(o.thick - 2 * o.depth).toFixed(2), b: o.thick }) : "")
      : t("face.invalid"));
    out.warn(o.thick > 0 && o.height > 0 && o.thick - 2 * o.depth < o.height - 1e-6 ? t("face.warnThin", { h: o.height }) : "");
    out.off(!res.lines.length);
  };
  // Zustellung folgt dem Werkzeug und dem Abtrag, bis man sie selbst ändert
  let autoStep = true;
  const autoStepZ = () => { if (autoStep) { o.stepZ = Math.min(o.depth, +(tool().stepZ || 1).toFixed(2)); out.val("face-stepz", String(o.stepZ)); } };
  /** Eingaben aus dem Fenster – für beide Fenster gleich */
  const ctl: FCtl = {
    input: (id, raw) => {
      const f = fields.find(x => x[0] === id)?.[1];
      if (!f) return;
      const v = parseFloat(raw);
      if (Number.isFinite(v) && (v >= 0 || f === "x0" || f === "y0")) (o as any)[f] = v;
      if (f === "stepZ") autoStep = false;
      if (f === "depth") autoStepZ();
      refresh();
    },
    tool: v => { o.toolId = v; autoStepZ(); refresh(); },
    dir: v => { o.dir = v as "x" | "y"; refresh(); },
    close: () => out.remove(),
    load: () => {
      const tl = tool();
      const g = facingGcode(params(), tl, tl.rpm || 12000);
      if (!g) return;
      try { localStorage.setItem(KEY, JSON.stringify({ depth: o.depth, over: o.over, dir: o.dir, toolId: o.toolId })); } catch { /* egal */ }
      if (loadGcodeFromText(g, t(k("face.jobName"), { d: o.depth }), log)) {
        log(t(k("face.loaded"), { d: o.depth }));
        onDone?.(o.depth);
        out.remove();
      }
    },
  };
  const ui = options.rust2d ? await loadRustUi() : null;
  out = ui?.open_facing && options.rust2d ? facingRust(ui, spec, ctl) : facingTs(spec, ctl);
  refresh();
}

type FRow = { id: string; label: string; unit: string; step: string; tip: string };
/** Was das Fenster zeigt (Texte schon übersetzt) */
type FSpec = {
  title: string; intro: string; top: FRow[]; toolLabel: string; tools: [string, string][]; mid: FRow[]; dirLabel: string; dirs: [string, string][];
  steps: string[]; load: string; close: string; vals: Record<string, string>; tool: string; dir: string;
};
/** Was das Fenster anzeigt – im bisherigen Fenster das DOM, im Rust-Fenster eine Meldung an Rust */
type FOut = { info(text: string): void; warn(text: string): void; off(b: boolean): void; val(id: string, v: string): void; remove(): void };
type FCtl = { input(id: string, raw: string): void; tool(v: string): void; dir(v: string): void; load(): void; close(): void };

/** Rust-Fenster (Schalter „Rust“): Rust zeichnet das Fenster, Rechnen und Laden bleiben hier */
function facingRust(ui: any, spec: FSpec, ctl: FCtl): FOut {
  let cb: ((json: string) => void) | null = null;
  const tell = (m: object) => cb?.(JSON.stringify(m));
  ui.open_facing(JSON.stringify(spec), { bind: (f: (json: string) => void) => { cb = f; }, input: ctl.input, tool: ctl.tool, dir: ctl.dir, load: ctl.load, close: ctl.close });
  return {
    info: text => tell({ info: text }),
    warn: text => tell({ warn: text }),
    off: b => tell({ off: b }),
    val: (id, v) => tell({ val: [id, v] }),
    remove: () => ui.close_facing(),
  };
}

function facingTs(spec: FSpec, ctl: FCtl): FOut {
  const num = (r: FRow) =>
    `<div class="dlg-row"${r.tip ? ` data-tip="${esc(r.tip)}"` : ""}><span>${esc(r.label)}</span><span class="dlg-num"><input id="${r.id}" type="number" min="0" step="${r.step}" class="prop-input"><em>${r.unit}</em></span></div>`;
  const ov = document.createElement("div");
  ov.id = "face-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:min(520px, calc(100vw - 32px));">
      <h3>${esc(spec.title)}</h3>
      <div class="dlg-hint">${esc(spec.intro)}</div>
      ${spec.top.map(num).join("")}
      <div class="dlg-row"><span>${esc(spec.toolLabel)}</span>
        <select id="face-tool" class="prop-input" style="width:260px;max-width:60%;">${spec.tools.map(([id, l]) =>
          `<option value="${esc(id)}">${esc(l)}</option>`).join("")}</select></div>
      ${spec.mid.map(num).join("")}
      <div class="dlg-row"><span>${esc(spec.dirLabel)}</span><select id="face-dir" class="prop-input" style="width:auto;">
        ${spec.dirs.map(([v, l]) => `<option value="${v}">${esc(l)}</option>`).join("")}</select></div>
      <div class="dlg-hint" id="face-info"></div>
      <div class="dlg-hint" id="face-warn" style="color:var(--lt-amber, #ffb454);"></div>
      <ol class="dlg-hint" style="margin:6px 0 0 18px;padding:0;">
        ${spec.steps.map(s => `<li>${esc(s)}</li>`).join("")}
      </ol>
      <div class="dlg-buttons">
        <button id="face-load" class="btn-primary">${esc(spec.load)}</button>
        <button id="face-close" class="btn-secondary" style="margin-left:auto;">${esc(spec.close)}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = <E extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector("#" + id) as E;
  for (const id of Object.keys(spec.vals)) $(id).value = spec.vals[id];
  $<HTMLSelectElement>("face-tool").value = spec.tool;
  $<HTMLSelectElement>("face-dir").value = spec.dir;
  for (const id of Object.keys(spec.vals)) $(id).addEventListener("input", () => ctl.input(id, $(id).value));
  $<HTMLSelectElement>("face-tool").addEventListener("change", () => ctl.tool($<HTMLSelectElement>("face-tool").value));
  $<HTMLSelectElement>("face-dir").addEventListener("change", () => ctl.dir($<HTMLSelectElement>("face-dir").value));
  $<HTMLButtonElement>("face-close").onclick = ctl.close;
  $<HTMLButtonElement>("face-load").onclick = ctl.load;
  return {
    info: text => { $<HTMLElement>("face-info").textContent = text; },
    warn: text => { $<HTMLElement>("face-warn").textContent = text; },
    off: b => { $<HTMLButtonElement>("face-load").disabled = b; },
    val: (id, v) => { $(id).value = v; },
    remove: () => ov.remove(),
  };
}
