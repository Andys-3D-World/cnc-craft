/**
 * DIALOG „Foto mit dem V-Stichel“ (Fräse): Bild → parallele V-Nuten, deren Breite die Helligkeit nachbildet.
 * Gerechnet wird in photoVcarve.ts. Hier: Werte, Vorschau, G-Code als Auftrag laden oder speichern – gestartet wird nichts.
 */
import { wrapProgram, WRAP_TEXTS } from "../gcWrap";
import { isLathe } from "../machineMode";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, ascii, tMm } from "../i18n/i18n";
import { getTools, MillingTool, DEFAULT_PLUNGE } from "../toolLibrary";
import { spindleCode } from "../spindleDir";
import { loadGcodeFromText } from "../machineStream";
import { bedSizeMm, options } from "../editor/editorState";
import { loadImage, toGray } from "../importers/imageTrace";
import { resampleGray } from "../relief/imageRelief.ts";
import { withPost, postedText, postFileName, postExtensions } from "../post/postExport";
import { coneDepth, photoRun, PhotoOpts, PhotoPlan, tooMuch, widthAtDepth } from "../photoVcarve.ts";
import { dialogCalc } from "../dialogCalc";
import { Frame, fBtn, fCheck, fNum, fSel, openFrame } from "./formWindow";
import { smallStart } from "../rustSmallPaint";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_photo_vcarve";
const SAFE_Z = 5.0; // wie cam.ts

/** G-Code aus dem Plan */
/** Bahnen und Plan eines Fotos – in der App von Rust (photovcarve.rs, photo_check), sonst von photoVcarve.ts */
interface PhotoOut { plan: PhotoPlan; lines: string[]; cut: number; air: number; width: number }

/** grob: Schneiden im Vorschub, Wege oben mit 3000 mm/min, je Stück ein Eintauchen */
function photoMinutes(r: PhotoOut, tool: MillingTool): number {
  const feed = tool.feedrate || 800, plunge = tool.plungeFeed ?? DEFAULT_PLUNGE;
  return r.cut / feed + r.air / 3000 + r.plan.segs.length * 2 / plunge;
}

/** G-Code des Fotos – der Rahmen um die Bahnen kommt aus Rust (gc_wrap), sonst wie bisher (photoGcodeTs) */
function photoGcode(r: PhotoOut, o: PhotoOpts, tool: MillingTool): string {
  const head = { key: "pvc.gcHead", vals: [["w", o.w], ["h", o.h], ["s", o.spacing]] as [string, number][] };
  return wrapProgram({
    texts: Object.fromEntries([head.key, ...WRAP_TEXTS].map(k => [k, ascii(tMm(k))])), head, name: ascii(String(tool.name)),
    d: tool.diameter, rpm: Math.round(tool.rpm || 12000), spindle: spindleCode("M3"), lines: r.lines
  }) ?? photoGcodeTs(r, o, tool);
}

export function photoGcodeTs(r: PhotoOut, o: PhotoOpts, tool: MillingTool): string {
  const c = (key: string, v?: Record<string, string | number>) => `(${ascii(tMm(key, v))})`;
  const rpm = Math.round(tool.rpm || 12000);
  return [
    c("pvc.gcHead", { w: o.w, h: o.h, s: o.spacing }),
    c("gc.tool", { name: tool.name, d: tool.diameter.toFixed(1) }),
    `G21 ${c("gc.unitMm")}`, `G90 ${c("gc.absolute")}`, "G17",
    `G0 Z${SAFE_Z.toFixed(2)} ${c("gc.safeZ")}`,
    `${spindleCode("M3")} S${rpm} ${c("gc.spindleOn", { rpm })}`,
    `G4 P3 ${c("gc.spinUp")}`,
    ...r.lines,
    `M5 ${c("gc.spindleOff")}`,
    `G0 X0 Y0 ${c("gc.park")}`,
    `M30 ${c("gc.end")}`
  ].join("\n") + "\n";
}

/** Fenster öffnen – mit dem Schalter „Rust“ als Rust-Teil (src-ui/photow.rs), sonst wie bisher */
export async function openPhotoVcarve(name: string, bytes: Uint8Array, log: (s: string) => void) {
  const ui = options.rust2d ? await loadRustUi() : null;
  if (!ui?.photo_vcarve_open) return openPhotoVcarveTs(name, bytes, log);
  // Rust hält Werte, Vorschau und Hinweise; Rechnen, Fenster-Rahmen, G-Code, Laden und Speichern bleiben hier
  const host = {
    t, isLathe, getTools, loadImage, toGray, bedSizeMm, resampleGray, photoRun, dialogCalc, openFrame, fNum, fSel, fCheck, fBtn, smallStart,
    DEFAULT_PLUNGE, photoGcode, loadGcodeFromText, postFileName, postExtensions, save,
    gcodeText: (r: PhotoOut, p: PhotoOpts, tool: MillingTool, lg: (s: string) => void) => postedText(withPost(() => photoGcode(r, p, tool)), lg),
    writeText: (p: string, text: string) => writeFile(p, new TextEncoder().encode(text)),
  };
  return ui.photo_vcarve_open(host, name, bytes, log);
}

export async function openPhotoVcarveTs(name: string, bytes: Uint8Array, log: (s: string) => void) {
  if (isLathe()) { log(t("deco.onlyMill")); return; }
  document.getElementById("pvc-overlay")?.remove();
  const tools = getTools().filter(x => (x.type === "vbit" || x.type === "chamfer") && x.angle > 0);
  if (!tools.length) { log(t("pvc.noTool")); return; }
  const img = await loadImage(name, bytes);
  const { gray, W, H } = toGray(img);
  const bed = bedSizeMm();

  const first = tools.find(x => x.type === "vbit") || tools[0];
  const o = { toolId: first.id, x0: 10, y0: 10, w: Math.min(150, Math.max(20, bed.w - 20)), h: 0, spacing: 0.8, maxDepth: 1, stepDown: 0, lines: 45, contrast: 1, gamma: 1, invert: false };
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || "{}");
    for (const k of ["w", "spacing", "maxDepth", "lines", "contrast", "gamma", "invert"] as const) if (typeof s[k] === typeof o[k] && (typeof s[k] !== "number" || Number.isFinite(s[k]))) (o as any)[k] = s[k];
    if (tools.some(x => x.id === s.toolId)) o.toolId = s.toolId;
  } catch { /* Standard */ }
  const tool = () => tools.find(x => x.id === o.toolId) || first;
  o.h = +(o.w * H / W).toFixed(2);
  o.stepDown = Math.max(0.05, +(tool().stepZ || 1).toFixed(2));

  const fields: [string, "w" | "h" | "x0" | "y0" | "spacing" | "maxDepth" | "stepDown" | "contrast" | "gamma", number, number][] = [
    ["pvc-w", "w", 1, 5000], ["pvc-h", "h", 1, 5000], ["pvc-x0", "x0", -5000, 5000], ["pvc-y0", "y0", -5000, 5000], ["pvc-spacing", "spacing", 0.1, 10],
    ["pvc-depth", "maxDepth", 0.05, 20], ["pvc-step", "stepDown", 0.05, 20], ["pvc-contrast", "contrast", 0.2, 5], ["pvc-gamma", "gamma", 0.2, 5]];
  let fr: Frame | null = null;
  const fill = () => fr?.fill(Object.fromEntries(fields.map(([id, k]) => [id, String(o[k])])), { "pvc-tool": o.toolId, "pvc-lines": String(o.lines) }, { "pvc-invert": o.invert });
  const opts = (): PhotoOpts => {
    const tl = tool();
    return { x0: o.x0, y0: o.y0, w: o.w, h: o.h, spacing: o.spacing, angle: tl.angle, tipDia: tl.tipDia, toolDia: tl.diameter, maxDepth: o.maxDepth, stepDown: o.stepDown, lines: o.lines };
  };

  let plan: PhotoPlan | null = null;
  /** das aufbereitete Bild zur neuesten Anfrage (zu groß für den Vergleichs-Schlüssel der Anfrage) */
  let cur: { g: Float32Array; nx: number; ny: number; at: (u: number, v: number) => number } | null = null;
  type PvIn = { p: PhotoOpts; feed: number; plunge: number; look: string };
  const body = (x: PvIn) => {
    const grid = cur!;
    const head = new TextEncoder().encode(JSON.stringify({ opts: x.p, nx: grid.nx, ny: grid.ny, feed: x.feed, plunge: x.plunge, safeZ: SAFE_Z }));
    const b = new Uint8Array(4 + head.length + grid.g.length * 4);
    new DataView(b.buffer).setUint32(0, head.length, true);
    b.set(head, 4);
    b.set(new Uint8Array(grid.g.buffer, grid.g.byteOffset, grid.g.length * 4), 4 + head.length);
    return b;
  };
  // nur Rust (photovcarve.rs): in der App über die Brücke, sonst sofort als WebAssembly (photoRun)
  const calc = dialogCalc<PvIn, PhotoOut>("photo_check", x => body(x) as unknown as Record<string, unknown>,
    x => photoRun(cur!.g, cur!.nx, cur!.ny, x.p, x.feed, x.plunge, SAFE_Z), (r, x) => shown(r, x), { usable: r => !!r.plan && Array.isArray(r.plan.segs) && Array.isArray(r.lines) && [r.cut, r.air, r.width, r.plan.deepest, r.plan.clipped].every(Number.isFinite) });
  const compute = () => {
    const p = opts();
    if (tooMuch(p)) { plan = null; calc.drop(); fr?.text("pvc-warn", t("pvc.tooMuch")); fr?.text("pvc-info", ""); enable(); return; }
    // Bild auf das Raster der Linien bringen (feiner sieht man nicht), dann Kontrast und Helligkeit
    const cell = Math.max(0.1, o.spacing / 2);
    const nx = Math.max(2, Math.min(1500, Math.round(o.w / cell))), ny = Math.max(2, Math.min(1500, Math.round(o.h / cell)));
    const look = JSON.stringify([nx, ny, o.invert, o.contrast, o.gamma, o.w, o.h]);
    if (!cur || (cur as any).look !== look) {
      const g = resampleGray(gray, W, H, nx, ny);
      for (let i = 0; i < g.length; i++) {
        let v = 1 - g[i] / 255;
        if (o.invert) v = 1 - v;
        v = Math.max(0, Math.min(1, (v - 0.5) * o.contrast + 0.5));
        g[i] = Math.pow(v, o.gamma);
      }
      const W0 = o.w, H0 = o.h;
      const at = (u: number, v: number) => {
        const fx = Math.max(0, Math.min(nx - 1, u / W0 * (nx - 1))), fy = Math.max(0, Math.min(ny - 1, (1 - v / H0) * (ny - 1)));
        const i = Math.min(nx - 2, Math.floor(fx)), j = Math.min(ny - 2, Math.floor(fy)), a = fx - i, b = fy - j;
        return (g[j * nx + i] * (1 - a) + g[j * nx + i + 1] * a) * (1 - b) + (g[(j + 1) * nx + i] * (1 - a) + g[(j + 1) * nx + i + 1] * a) * b;
      };
      cur = Object.assign({ g, nx, ny, at }, { look });
    }
    const tl = tool();
    calc.request({ p, feed: tl.feedrate || 800, plunge: tl.plungeFeed ?? DEFAULT_PLUNGE, look });
  };
  const shown = (r: PhotoOut, x: PvIn) => {
    if (!fr?.alive()) return;
    const p = x.p;
    plan = r.plan;
    draw(p, plan);
    fr.text("pvc-info", plan.segs.length
      ? t("pvc.info", { n: plan.lines, d: plan.deepest.toFixed(2), b: r.width.toFixed(2), m: Math.max(1, Math.round(photoMinutes(r, tool()))) })
      : t("pvc.empty"));
    const warn: string[] = [];
    if (plan.clipped > 0.02) warn.push(t("pvc.warnClip", { p: Math.round(plan.clipped * 100), d: Math.min(p.maxDepth, coneDepth(p)).toFixed(2) }));
    if (tool().tipDia > p.spacing / 2) warn.push(t("pvc.warnTip", { d: tool().tipDia }));
    if (p.x0 < -1e-6 || p.y0 < -1e-6 || p.x0 + p.w > bed.w + 1e-6 || p.y0 + p.h > bed.h + 1e-6) warn.push(t("pvc.warnBed", { w: bed.w, h: bed.h }));
    fr.text("pvc-warn", warn.join(" "));
    enable();
  };
  /** Ergebnis zu den aktuellen Einstellungen (null: nichts zu fräsen) */
  const ready = async () => {
    compute();
    const got = await calc.settle();
    return fr?.alive() && got && got.r.plan.segs.length ? got : null;
  };
  const enable = () => { for (const id of ["pvc-load", "pvc-save"]) fr?.off(id, !plan?.segs.length); };

  /** Vorschau: so breit, wie die Nuten werden */
  const draw = (p: PhotoOpts, pl: PhotoPlan) => {
    const cv = fr!.canvas();
    const k = Math.min(900 / p.w, 900 / p.h);
    cv.width = Math.max(1, Math.round(p.w * k)); cv.height = Math.max(1, Math.round(p.h * k));
    // Schalter „Rust“: über die gemeinsame Rust-Fläche (rustSmallPaint.ts), sonst wie bisher
    const sm = smallStart(cv, 1, () => draw(p, pl)), ctx = sm.ctx;
    const [board, groove] = o.invert ? ["#2c2a28", "#e6d2b0"] : ["#e6d2b0", "#3a2a1c"];
    ctx.fillStyle = board; ctx.fillRect(0, 0, cv.width, cv.height);
    ctx.fillStyle = groove;
    const X = (x: number) => (x - p.x0) * k, Y = (y: number) => cv.height - (y - p.y0) * k;
    for (const s of pl.segs) {
      // Band mit der Breite der Nut: eine Seite hin, die andere zurück
      const dx = s[s.length - 1].x - s[0].x, dy = s[s.length - 1].y - s[0].y, l = Math.hypot(dx, dy) || 1, nx = -dy / l, ny = dx / l;
      ctx.beginPath();
      const side = (q: typeof s[number], sg: number) => { const r = widthAtDepth(q.d, p) / 2 * sg; ctx.lineTo(X(q.x + nx * r), Y(q.y + ny * r)); };
      for (const q of s) side(q, 1);
      for (let i = s.length - 1; i >= 0; i--) side(s[i], -1);
      ctx.fill();
    }
    sm.end();
  };

  let timer = 0;
  const later = () => { clearTimeout(timer); timer = window.setTimeout(() => { if (fr?.alive()) compute(); }, 120); };
  const keep = () => { try { localStorage.setItem(KEY, JSON.stringify({ toolId: o.toolId, w: o.w, spacing: o.spacing, maxDepth: o.maxDepth, lines: o.lines, contrast: o.contrast, gamma: o.gamma, invert: o.invert })); } catch { /* egal */ } };
  const close = () => { clearTimeout(timer); calc.close(); fr?.remove(); };
  const load = async () => {
    const got = await ready();
    if (!got) return;
    keep();
    if (loadGcodeFromText(photoGcode(got.r, got.o.p, tool()), t("pvc.jobName", { name }), log)) { log(t("pvc.loaded")); close(); }
  };
  const saveIt = async () => {
    const got = await ready();
    if (!got) return;
    keep();
    const text = await postedText(withPost(() => photoGcode(got.r, got.o.p, tool())), log);
    if (text === null) return;
    try {
      const filePath = await save({ title: t("rp.saveGcode"), defaultPath: postFileName(name.replace(/\.[^.]+$/, "") + "-v.gcode"), filters: [{ name: t("stream.dlgFilter"), extensions: postExtensions() }] });
      if (filePath) { await writeFile(filePath, new TextEncoder().encode(text)); log(t("gcw.saved", { p: filePath })); }
    } catch (err) { log(t("gcw.saveError", { e: String(err) })); }
  };
  const num = (id: string, label: string, unit = "mm", step = "0.1", tip = "") => fNum(id, label, unit, step, tip);
  fr = await openFrame({
    ov: "pvc-overlay", width: "min(980px, calc(100vw - 32px))", head: `🖼️ ${t("pvc.title")} `, sub: name, intro: t("pvc.intro"),
    form: [
      fSel("pvc-tool", "pvc.tool", tools.map(x => [x.id, `${x.name} · ${x.angle}°`])),
      num("pvc-w", "c3d.sizeX"), num("pvc-h", "c3d.sizeY"), num("pvc-x0", "c3d.posX"), num("pvc-y0", "c3d.posY"),
      num("pvc-spacing", "pvc.spacing", "mm", "0.05", "pvc.spacingTip"), num("pvc-depth", "pvc.maxDepth", "mm", "0.1", "pvc.maxDepthTip"), num("pvc-step", "c3d.stepDown"),
      fSel("pvc-lines", "pvc.lines", [0, 45, 90, 135].map(a => [String(a), `${a}°`]), "width:auto;"),
      num("pvc-contrast", "rlf.contrast", "", "0.1"), num("pvc-gamma", "rlf.gamma", "", "0.1", "pvc.gammaTip"),
      fCheck("pvc-invert", "pvc.invert", "", "pvc.invertTip")],
    info: { id: "pvc-info", style: "" }, warn: { id: "pvc-warn", style: "color:var(--lt-amber, #ffb454);" },
    canvas: { id: "pvc-cv", style: "width:100%;border-radius:6px;display:block;" },
    buttons: [fBtn("pvc-load", "btn-primary", t("c3d.load")), fBtn("pvc-save", "btn-secondary", `💾 ${t("c3d.save")}`)],
    close: { id: "pvc-close", text: t("dlg.close") },
  }, {
    input: (id, value) => {
      const f = fields.find(x => x[0] === id);
      if (!f) return;
      const [, k, lo, hi] = f, v = parseFloat(value);
      if (!Number.isFinite(v) || v < lo || v > hi) return;
      o[k] = v;
      // Seitenverhältnis des Fotos bleibt
      if (k === "w") o.h = +(v * H / W).toFixed(2);
      if (k === "h") o.w = +(v * W / H).toFixed(2);
      fill(); later();
    },
    change: () => fill(),
    select: (id, v) => {
      if (id === "pvc-tool") { o.toolId = v; o.stepDown = Math.max(0.05, +(tool().stepZ || 1).toFixed(2)); fill(); later(); }
      if (id === "pvc-lines") { o.lines = +v; later(); }
    },
    check: (id, on) => { if (id === "pvc-invert") { o.invert = on; later(); } },
    click: id => { if (id === "pvc-load") void load(); if (id === "pvc-save") void saveIt(); },
    close,
  });
  fill();
  compute();
}
