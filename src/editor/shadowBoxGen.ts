/**
 * SCHATTENBOX / LICHTBOGEN – Fenster (Generatoren): Umriss, Größe, Anzahl Schichten, Landschaft (🎲 neu würfeln),
 * Sterne/Mond, Schleife, Standfuß mit Schlitzen, Text (vorn stehend oder hinten graviert, mit Schriftwahl).
 * Vorschau zeigt alle Schichten übereinander wie fertig gebaut.
 * „Aufs Bett“ legt alle Teile nebeneinander (jedes eine Gruppe). Geometrie: shadowBox.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import polygonClipping from "polygon-clipping";
import { app, bedSizeMm, options } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { traceTextWithFont } from "./textTool";
import { createFontPicker } from "./fontPicker";
import type { OrnamentText } from "../ornament";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { noWindowCopy, readInRust } from "../importers/importRust";
import { bounds, union, type ScoreLine, type XY } from "../nameConnect";
import { SCENE_KINDS, type SceneKind } from "../landscape";
import { themeList, type Theme } from "../themes";
import { themeSelectHtml, fillSelect, isTheme } from "./themePicker";
import { BOX_SHAPES, type BoxShape, type Sky, type ShadowBoxOptions, type ShadowBoxResult } from "../shadowBox";

const KEY = "cnc_craft_shadowbox";
type TextPos = "none" | "front" | "back";
interface Opts extends ShadowBoxOptions { text: string; line2: string; font: string; bold: boolean }
const DEF: Opts = { text: "", line2: "", font: "Pacifico", bold: false, textPos: "front", theme: "christmas", shape: "bell", h: 220, layers: 3, frame: 9, scene: "village", seed: 1, sky: "engrave", bow: true, stand: true, t: 3, gap: 6, cable: true };
const SKIES: Sky[] = ["engrave", "cut", "none"];
const SCENES = SCENE_KINDS.filter(k => k !== "none");
/** Umrisse und Landschaften eines Themas (Umrisse nur, die es als Schattenbox gibt; sonst alle) */
const shapesOf = (th: Theme) => { const l = themeList(th, "shapes").filter(s => (BOX_SHAPES as string[]).includes(s)); return l.length ? l : BOX_SHAPES; };
const scenesOf = (th: Theme) => { const l = themeList(th, "scenes").filter(s => s !== "none"); return l.length ? l : SCENES; };

const POSITIONS: TextPos[] = ["front", "back"];

function load(): Opts {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: Opts = { ...DEF };
    for (const k of ["text", "line2", "font"] as const) if (typeof s[k] === "string") o[k] = s[k].slice(0, 60);
    if (typeof s.bold === "boolean") o.bold = s.bold;
    if (POSITIONS.includes(s.textPos)) o.textPos = s.textPos;
    for (const k of ["h", "layers", "frame", "seed", "t", "gap"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    for (const k of ["bow", "stand", "cable"] as const) if (typeof s[k] === "boolean") o[k] = s[k];
    if (BOX_SHAPES.includes(s.shape)) o.shape = s.shape;
    if (SCENES.includes(s.scene)) o.scene = s.scene;
    if (isTheme(s.theme)) o.theme = s.theme;
    if (SKIES.includes(s.sky)) o.sky = s.sky;
    return o;
  } catch { return { ...DEF }; }
}

/** Text nachzeichnen: geschlossene Konturen als Fläche (Gerade/Ungerade), Einzellinien-Schrift als Linien */
async function traceText(o: Opts): Promise<OrnamentText> {
  const text = [o.text, o.line2].map(s => s.trim()).filter(Boolean).join("\n");
  if (!text) return { area: [], lines: [] };
  // mehr Zeilenabstand, damit der Steg unter der ersten Zeile nicht an der zweiten klebt
  const tr = (await traceTextWithFont({ text, font: o.font, heightMm: 10, bold: o.bold, italic: false, align: "center", lineSpacing: 185, letterSpacing: 0 })).traced;
  const loops = tr.loops.map(l => l.map(p => [p.x, p.y] as XY));
  if (tr.closed?.some(c => !c)) return { area: [], lines: loops.filter(l => l.length >= 2).map((pts, i) => ({ pts, closed: tr.closed?.[i] !== false })) };
  const rings: Polygon[] = loops.filter(l => l.length >= 3).map(l => [l]);
  return { area: !rings.length ? [] : rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1)), lines: [] };
}

/** Vorschau: Grundplatte hinten, Schichten davor (vorn heller), daneben der Fuß von oben */
function previewSvg(r: ShadowBoxResult): string {
  const all = bounds(union([r.back, ...r.layers]));
  const fb = r.foot.length ? bounds(r.foot) : null;
  const gap = 12, fx = all.x1 + gap - (fb ? fb.x0 : 0);
  const W = all.x1 - all.x0 + (fb ? gap + (fb.x1 - fb.x0) : 0), H = all.y1 - all.y0;
  const tf = (x: number, y: number) => `${(x - all.x0 + 2).toFixed(2)},${(all.y1 - y + 2).toFixed(2)}`;
  const d = (m: MultiPolygon, dx = 0, dy = 0) => m.map(p => p.map(rg => rg.map(([x, y], i) => `${i ? "L" : "M"}${tf(x + dx, y + dy)}`).join("") + "Z").join("")).join("");
  const n = r.layers.length;
  const shade = (i: number) => { const k = n > 1 ? 1 - i / (n - 1) : 1; return `rgb(${Math.round(150 + 80 * k)},${Math.round(105 + 85 * k)},${Math.round(60 + 80 * k)})`; };
  const sw = (Math.max(W, H) / 400).toFixed(2);
  const ln = (l: ScoreLine) => l.pts.map(([x, y], i) => `${i ? "L" : "M"}${tf(x, y)}`).join("") + (l.closed ? "Z" : "");
  return `<svg viewBox="0 0 ${(W + 4).toFixed(1)} ${(H + 4).toFixed(1)}" style="width:100%;max-height:330px;">
    <path d="${d(r.back)}" fill="#2c3550" fill-rule="evenodd" stroke="#1a1f30" stroke-width="${sw}"/>
    <path d="${d(r.backEngrave)}" fill="#f2d98a" fill-rule="evenodd"/>
    <path d="${r.backLines.map(ln).join("")}" fill="none" stroke="#f2d98a" stroke-width="${sw}"/>
    ${r.layers.map((_, i) => i).reverse().map(i => `<path d="${d(r.layers[i])}" fill="${shade(i)}" fill-rule="evenodd" stroke="#5a3a1c" stroke-width="${sw}"/>`).join("")}
    ${fb ? `<path d="${d(r.foot, fx, all.y0 - fb.y0)}" fill="#c98a4b" fill-rule="evenodd" stroke="#5a3a1c" stroke-width="${sw}"/>` : ""}</svg>`;
}

/** Texte für das Fenster in Rust (src-ui/sb.rs), schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("sb."), ...keysWithPrefix("deco.theme"), ...keysWithPrefix("orn.scene."), "orn.dice", "orn.line2", "orn.dropped", "box.t",
    "text.font", "text.bold", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("shadowBox", 20);
  return out;
}

/** Teile aufs Bett und melden – für beide Fenster (die Werte sind schon gespeichert) */
function insertShadowBox(r: ShadowBoxResult, log: (s: string) => void, done: () => void) {
  const { n, over } = place(r);
  log(t("sb.done", { n }));
  if (over) log(t("sb.bigger"));
  done();
}

export function openShadowBoxDialog(log: (s: string) => void, done: () => void) {
  // Test-Schalter „Rust“: das Fenster selbst in Rust (src-ui/sb.rs); ohne Rust das bisherige Fenster
  if (options.rust2d) {
    const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
    void loadRustUi().then(ui => inEdit(() => {
      if (!ui?.open_shadow_box_dialog) { openShadowBoxDialogTs(log, done); return; }
      // die Schrift liest weiter das Fenster: Text nachzeichnen und die Schriftauswahl
      const host = {
        trace: (text: string, line2: string, font: string, bold: boolean, cb: (json: string) => void) => {
          void traceText({ ...DEF, text, line2, font, bold }).then(r => cb(JSON.stringify(r)), () => cb(JSON.stringify({ area: [], lines: [] })));
        },
        fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
      };
      try {
        ui.open_shadow_box_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), host, (json: string) => {
          const { o, r } = JSON.parse(json) as { o: Opts; r: ShadowBoxResult };
          saveSettings(KEY, o);
          insertShadowBox(r, log, done);
        });
      } catch (e) { console.warn("shadow box window in Rust failed:", e); openShadowBoxDialogTs(log, done); }
    }));
    return;
  }
  openShadowBoxDialogTs(log, done);
}

function openShadowBoxDialogTs(log: (s: string) => void, done: () => void) {
  const o = load();
  document.getElementById("sbox-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "sbox-dialog-overlay";
  ov.className = "dlg-overlay";
  const num = (id: string, key: string, v: number, step = "1", min = "0") =>
    `<label class="prop-row">${t(key)}<input id="${id}" type="number" step="${step}" min="${min}" value="${v}" class="prop-input"></label>`;
  const sel = (id: string, key: string, list: string[], prefix: string) =>
    `<label class="prop-row">${t(key)}<select id="${id}" class="prop-input" style="width:auto;">${list.map(k => `<option value="${k}">${t(prefix + k)}</option>`).join("")}</select></label>`;
  const chk = (id: string, key: string, on: boolean) =>
    `<label class="prop-row" style="cursor:pointer;"><span>${t(key)}</span><input id="${id}" type="checkbox" ${on ? "checked" : ""} style="width:auto;"></label>`;
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:min(760px, calc(100vw - 32px));">
      <h3>${icon("shadowBox", 20)}${t("sb.title")}</h3>
      <div class="dlg-hint">${t("sb.desc")}</div>
      <div class="box-grid">
        <div class="box-fields">
          ${themeSelectHtml("sb-theme", "prop-row")}
          ${sel("sb-shape", "sb.shape", BOX_SHAPES, "sb.shape.")}
          ${num("sb-h", "sb.h", o.h, "5", "60")}
          ${num("sb-layers", "sb.layers", o.layers, "1", "1")}
          ${num("sb-frame", "sb.frame", o.frame, "0.5", "3")}
          ${sel("sb-scene", "sb.scene", SCENES, "orn.scene.")}
          <button id="sb-dice" class="btn-secondary" type="button" style="width:100%;margin:2px 0 6px;">🎲 ${t("orn.dice")}</button>
          ${sel("sb-sky", "sb.sky", SKIES, "sb.sky.")}
          <label class="prop-row">${t("sb.text")}<input id="sb-text" type="text" maxlength="40" class="prop-input" style="width:150px;"></label>
          <label class="prop-row">${t("orn.line2")}<input id="sb-line2" type="text" maxlength="40" class="prop-input" style="width:150px;"></label>
          <div class="sb-only-text">
            <label class="prop-row">${t("text.font")}<div id="sb-font" style="width:150px;"></div></label>
            <label class="prop-row" style="cursor:pointer;"><span>${t("text.bold")}</span><input id="sb-bold" type="checkbox" style="width:auto;"></label>
            ${sel("sb-tpos", "sb.textPos", POSITIONS, "sb.textPos.")}
          </div>
          ${chk("sb-bow", "sb.bow", o.bow)}
          ${chk("sb-cable", "sb.cable", o.cable)}
          ${chk("sb-stand", "sb.stand", o.stand)}
          <div class="sb-only-stand">${num("sb-t", "box.t", o.t, "0.1", "1")}${num("sb-gap", "sb.gap", o.gap, "0.5", "0")}</div>
        </div>
        <div class="box-prev"><div id="sb-svg" style="flex:1;display:flex;align-items:center;"></div><div id="sb-info" class="dlg-hint"></div></div>
      </div>
      <div class="dlg-hint">${t("sb.hint")}</div>
      <div class="dlg-buttons">
        <button id="sb-cancel" class="btn-secondary">${t("dlg.cancel")}</button>
        <button id="sb-ok" class="btn-primary">✔ ${t("sb.create")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = <E extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector("#" + id) as E;
  $<HTMLSelectElement>("sb-sky").value = o.sky;
  // Werte per value setzen (der Text ist fremder Text – nie ins innerHTML)
  $("sb-text").value = o.text; $("sb-line2").value = o.line2; $("sb-bold").checked = o.bold;
  $<HTMLSelectElement>("sb-tpos").value = o.textPos === "back" ? "back" : "front";
  let font = o.font;
  createFontPicker($<HTMLElement>("sb-font"), font, f => { font = f; schedule(); });
  const applyTheme = (th: Theme, keep: Partial<ShadowBoxOptions> = {}) => {
    fillSelect($<HTMLSelectElement>("sb-shape"), shapesOf(th), "sb.shape.", keep.shape);
    fillSelect($<HTMLSelectElement>("sb-scene"), scenesOf(th), "orn.scene.", keep.scene);
  };
  $<HTMLSelectElement>("sb-theme").value = o.theme || "christmas";
  applyTheme(o.theme || "christmas", o);
  $<HTMLSelectElement>("sb-theme").addEventListener("change", () => applyTheme($<HTMLSelectElement>("sb-theme").value as Theme));

  const read = (): Opts => {
    const n = (id: string, d: number, min: number, max: number) => { const v = parseFloat($(id).value); return Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : d; };
    return { theme: $<HTMLSelectElement>("sb-theme").value as Theme, shape: $<HTMLSelectElement>("sb-shape").value as BoxShape, h: n("sb-h", o.h, 60, 1000), layers: Math.round(n("sb-layers", o.layers, 1, 6)),
      frame: n("sb-frame", o.frame, 3, 50), scene: $<HTMLSelectElement>("sb-scene").value as SceneKind, seed: o.seed,
      sky: $<HTMLSelectElement>("sb-sky").value as Sky, bow: $("sb-bow").checked, stand: $("sb-stand").checked,
      t: n("sb-t", o.t, 1, 20), gap: n("sb-gap", o.gap, 0, 50), cable: $("sb-cable").checked,
      text: $("sb-text").value, line2: $("sb-line2").value, font, bold: $("sb-bold").checked,
      textPos: $<HTMLSelectElement>("sb-tpos").value as TextPos, textLines: [$("sb-text").value, $("sb-line2").value].filter(x => x.trim()).length };
  };
  let timer = 0, run = 0;
  /** Schattenbox mit Text rechnen (Schrift nachzeichnen ist asynchron) */
  // in der App rechnet Rust die Schattenbox (shadowbox.rs), sonst shadowBox.ts; die Schrift liest das Fenster
  const build = async (p: Opts) => {
    const text = await traceText(p);
    return readInRust<ShadowBoxResult>("shadow_box_check", { job: { o: p, text } }, noWindowCopy("shadow_box_check")); // nur noch Rust (shadowbox.rs)
  };
  const preview = async () => {
    const p = read(), my = ++run;
    ov.querySelectorAll<HTMLElement>(".sb-only-stand").forEach(el => { el.style.display = p.stand ? "" : "none"; });
    ov.querySelectorAll<HTMLElement>(".sb-only-text").forEach(el => { el.style.display = (p.text + p.line2).trim() ? "" : "none"; });
    const r = await build(p);
    if (my !== run) return; // inzwischen geändert
    $<HTMLElement>("sb-svg").innerHTML = previewSvg(r);
    const bb = bounds(r.back);
    $<HTMLElement>("sb-info").textContent = t("sb.info", { n: r.layers.length + 1 + (r.foot.length ? 1 : 0), w: (bb.x1 - bb.x0).toFixed(0), h: (bb.y1 - Math.max(bb.y0, 0)).toFixed(0) })
      + (r.dropped ? " · " + t("orn.dropped", { n: r.dropped }) : "");
  };
  const schedule = () => { clearTimeout(timer); timer = window.setTimeout(preview, 150); };
  ov.querySelectorAll("input, select").forEach(i => i.addEventListener(i.tagName === "SELECT" || (i as HTMLInputElement).type === "checkbox" ? "change" : "input", schedule));
  $<HTMLElement>("sb-dice").onclick = () => { o.seed = 1 + Math.floor(Math.random() * 99999); schedule(); };
  preview();

  const close = () => { clearTimeout(timer); run++; ov.remove(); };
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  $<HTMLElement>("sb-cancel").onclick = close;
  $<HTMLElement>("sb-ok").onclick = async () => {
    const p = read();
    saveSettings(KEY, p);
    const r = await build(p);
    if (!ov.isConnected) return; // inzwischen abgebrochen
    close();
    insertShadowBox(r, log, done);
  };
}

/** Teile in einer Reihe (bei Bedarf umbrechen), links unten mit 10 mm Rand; Schnitt stärkste Linien-Ebene, Sterne Füll-Ebene */
function place(r: ShadowBoxResult): { n: number; over: boolean } {
  const st = app(), bed = bedSizeMm(), layers = getLayers();
  const cutL = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const engL = layers.find(l => l.mode === "fill");
  const markL = layers.filter(l => l.mode === "line").sort((a, c) => a.power - c.power)[0];
  const source = t("sb.title");
  const parts: { cut: MultiPolygon; eng: MultiPolygon; lines: ScoreLine[] }[] = [...r.layers.map(l => ({ cut: l, eng: [] as MultiPolygon, lines: [] as ScoreLine[] })),
    { cut: r.back, eng: r.backEngrave, lines: r.backLines }];
  if (r.foot.length) parts.push({ cut: r.foot, eng: [], lines: [] });
  const made: any[] = [];
  let x = 10, y = 10, rowH = 0;
  for (const p of parts) {
    const b = bounds(p.cut), w = b.x1 - b.x0, h = b.y1 - b.y0;
    if (x > 10 && x + w > bed.w - 5) { x = 10; y += rowH + 8; rowH = 0; }
    const dx = x - b.x0, dy = y - b.y0, groupId = "sbox-" + newId();
    const px = (m: MultiPolygon): MultiPolygon => m.map(q => q.map(rg => rg.map(([qx, qy]) => [(qx + dx) * MM_TO_PIXEL, (qy + dy) * MM_TO_PIXEL] as [number, number])));
    made.push(...toShapes(px(p.cut), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
    made.push(...toShapes(px(p.eng), engL ? { laserLayerId: engL.id } : {}).map(s => ({ ...s, groupId, source, millingMode: "pocket", millingDepth: -0.5 })));
    for (const l of p.lines) made.push(createPolyline(l.pts.map(([qx, qy]) => ({ x: (qx + dx) * MM_TO_PIXEL, y: (qy + dy) * MM_TO_PIXEL })), l.closed, "on-line",
      { ...(markL ? { laserLayerId: markL.id } : {}), millingDepth: -0.3, isScore: true, groupId, source }));
    x += w + 8; rowH = Math.max(rowH, h);
  }
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
  return { n: parts.length, over: y + rowH > bed.h };
}
