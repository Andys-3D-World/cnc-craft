/**
 * TEXT-WERKZEUG: Text in fräsbare Konturen umwandeln.
 *
 * Schriften: mitgelieferte freie Schriften, jede Systemschrift oder eine eigene Datei (fonts.ts).
 * Einzellinien-Schrift: eigener Weg über offene Linien (singleLine.ts).
 *   1. Text wird sehr groß in ein unsichtbares Bild geschrieben.
 *   2. Die Buchstabenkanten werden mit "Marching Squares" sub-pixel-genau abgetastet.
 *   3. Überflüssige Punkte werden entfernt, Löcher (z.B. im "o") erkannt.
 *   4. Ergebnis: geschlossene Konturen in mm, als Gruppe eingefügt.
 *
 * Doppelklick auf einen Text (Auswahl-Werkzeug) öffnet ihn wieder zum Bearbeiten. Das Fenster ist ein Rust-Teil (src-ui/txtw.rs).
 */
import { app } from "./editorState";
import { Pt, createPolyline, groupBounds, newId, MM_TO_PIXEL } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { rustNowRaw } from "../wasm/rustNow";
import { smallStart } from "../rustSmallPaint";
import { loadRustUi } from "../rustUi";
import { t } from "../i18n/i18n";
import { FALLBACK_FONT, resolveFont } from "./fonts";
import { createFontPicker } from "./fontPicker";
import { traceSingleLine } from "./singleLine";
import { openTextOnPathEdit } from "./textOnPathTool";
import { fmtLen, unitName } from "../units";

export interface TextParams {
  text: string;
  font: string;
  heightMm: number;      // Höhe der Großbuchstaben in mm
  bold: boolean;
  italic: boolean;
  align: "left" | "center" | "right";
  lineSpacing: number;   // Zeilenabstand in % der Großbuchstaben-Höhe
  letterSpacing: number; // zusätzlicher Buchstabenabstand in mm
}

export const TEXT_DEFAULTS: TextParams = {
  text: "CNC Craft",
  font: FALLBACK_FONT,
  heightMm: 20,
  bold: false,
  italic: false,
  align: "left",
  lineSpacing: 170,
  letterSpacing: 0
};

let lastParams: TextParams = { ...TEXT_DEFAULTS };
let redrawHook: () => void = () => {};

export function setTextRedraw(fn: () => void) { redrawHook = fn; }

// =====================================================================
// TEXT -> KONTUREN
// =====================================================================

export interface TracedText {
  loops: Pt[][]; holes: boolean[]; width: number; height: number;
  closed?: boolean[]; // nur Einzellinien-Schrift: offene Linien (fehlt = alle geschlossen)
  baseline?: number;  // Höhe der Grundlinie über der Unterkante (Text auf Pfad)
  glyphOf?: number[]; // nur Einzellinien-Schrift: zu welchem Zeichen gehört die Linie (Text auf Pfad)
}

/** Ergebnis inkl. Hinweis, ob die gewünschte Schrift fehlte (dann Ersatzschrift) */
export interface TextResult { traced: TracedText; missing: boolean; }

/** Schrift laden (mitgeliefert/System/Datei) und Text in Konturen umwandeln */
export async function traceTextWithFont(p: TextParams): Promise<TextResult> {
  const rf = await resolveFont(p.font, p.bold, p.italic);
  if (rf.singleLine) return { traced: await traceSingleLine(p), missing: false };
  return { traced: traceText(p, rf.css), missing: rf.missing };
}

/**
 * Wandelt Text in Konturen um. Ergebnis in mm, Y nach oben,
 * Nullpunkt = linke untere Ecke der Umriss-Box.
 */
export function traceText(p: TextParams, cssFamily = p.font): TracedText {
  const lines = p.text.replace(/\r/g, "").split("\n");
  const fontCss = (px: number) => `${p.italic ? "italic " : ""}${p.bold ? "bold " : ""}${px}px "${cssFamily.replace(/"/g, "")}", sans-serif`;

  // Verhältnis Großbuchstaben-Höhe zu Schriftgröße bestimmen
  const probe = document.createElement("canvas").getContext("2d")!;
  probe.font = fontCss(100);
  const capRatio = (probe.measureText("H").actualBoundingBoxAscent || 72) / 100;

  // Auflösung: ca. 220 px Schriftgröße -> sehr glatte Kanten
  let fontPx = 220;
  const measureLines = (px: number) => {
    probe.font = fontCss(px);
    const ls = p.letterSpacing * (px * capRatio) / p.heightMm; // mm -> px
    return lines.map(l => {
      if (!ls) return probe.measureText(l).width;
      let w = 0;
      for (const ch of l) w += probe.measureText(ch).width + ls;
      return w;
    });
  };
  let widths = measureLines(fontPx);
  const maxCanvas = 12000;
  const maxW = Math.max(...widths, 1);
  if (maxW + fontPx > maxCanvas) {
    fontPx = Math.max(40, Math.floor((fontPx * (maxCanvas - fontPx)) / maxW));
    widths = measureLines(fontPx);
  }

  const lineH = fontPx * capRatio * (p.lineSpacing / 100); // Abstand der Grundlinien
  const pad = Math.ceil(fontPx * 0.5);
  const textW = Math.max(...widths, 1);
  const W = Math.ceil(textW + pad * 2 + fontPx * 0.3);
  const H = Math.ceil(lineH * (lines.length - 1) + fontPx * 1.3 + pad * 2);

  const canvas = document.createElement("canvas");
  canvas.width = W; canvas.height = H;
  const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
  ctx.fillStyle = "#000";
  ctx.fillRect(0, 0, W, H);
  ctx.fillStyle = "#fff";
  ctx.font = fontCss(fontPx);
  ctx.textBaseline = "alphabetic";
  const lsPx = p.letterSpacing * (fontPx * capRatio) / p.heightMm;

  lines.forEach((line, i) => {
    let x = pad;
    if (p.align === "center") x = pad + (textW - widths[i]) / 2;
    if (p.align === "right") x = pad + (textW - widths[i]);
    const y = pad + fontPx + i * lineH;
    if (!lsPx) ctx.fillText(line, x, y);
    else for (const ch of line) { ctx.fillText(ch, x, y); x += ctx.measureText(ch).width + lsPx; }
  });

  const img = ctx.getImageData(0, 0, W, H).data;
  const val = new Float32Array(W * H);
  for (let i = 0; i < W * H; i++) val[i] = img[i * 4]; // Rot-Kanal reicht (weiß auf schwarz)

  // Umrisse, Löcher und Verschieben auf links unten = (0,0): nur Rust
  const r = loopsInRust(val, W, H, p.heightMm / (fontPx * capRatio), true);
  return { loops: r.loops, holes: r.holes, width: r.width ?? 0, height: r.height ?? 0 };
}

/**
 * Kanten im Bild (weiß auf schwarz) → Konturen in mm (Y nach oben, Ursprung = Bild-Unterkante), Löcher erkannt – rechnet
 * nur Rust (imagetrace.rs text_loops, als WebAssembly). shift: links unten auf 0/0 schieben, dazu Breite und Höhe.
 */
function loopsInRust(val: Float32Array, W: number, H: number, mmPerPx: number, shift: boolean): { loops: Pt[][]; holes: boolean[]; width?: number; height?: number } {
  const head = new TextEncoder().encode(JSON.stringify({ w: W, h: H, mmPerPx, shift }));
  const body = new Uint8Array(4 + head.length + W * H * 4);
  new DataView(body.buffer).setUint32(0, head.length, true);
  body.set(head, 4);
  body.set(new Uint8Array(val.buffer, val.byteOffset, W * H * 4), 4 + head.length);
  const r = rustNowRaw<{ loops: Pt[][]; holes: boolean[]; width?: number; height?: number }>("text_loops_now", body);
  if (!r || !Array.isArray(r.loops) || !Array.isArray(r.holes)) throw new Error("text outlines: no answer from Rust (WebAssembly)");
  return r;
}

/**
 * Jeden Buchstaben einzeln nachzeichnen, aber an seiner Stelle im Schriftzug (eine Zeile, Zeichen für Zeichen
 * gesetzt wie bei Buchstabenabstand ≠ 0). Für den Namen-Generator: so weiß man, wo sich Buchstaben überlappen.
 * Leerzeichen liefern leere Einträge. Gemeinsamer Nullpunkt = linke untere Ecke aller Buchstaben.
 */
export function traceGlyphs(p: TextParams, cssFamily = p.font): TracedText[] {
  const line = p.text.replace(/\s*\n\s*/g, " ");
  const fontCss = (px: number) => `${p.italic ? "italic " : ""}${p.bold ? "bold " : ""}${px}px "${cssFamily.replace(/"/g, "")}", sans-serif`;
  const probe = document.createElement("canvas").getContext("2d")!;
  probe.font = fontCss(100);
  const capRatio = (probe.measureText("H").actualBoundingBoxAscent || 72) / 100;
  const fontPx = 220;
  probe.font = fontCss(fontPx);
  const mmPerPx = p.heightMm / (fontPx * capRatio);
  const lsPx = p.letterSpacing / mmPerPx;
  const pad = Math.ceil(fontPx * 0.15); // Rand – Schnörkel ragen manchmal über die gemessene Box hinaus
  const raw: { loops: Pt[][]; holes: boolean[] }[] = [];
  let x = 0;
  for (const ch of line) {
    const m = probe.measureText(ch);
    const left = Math.ceil(m.actualBoundingBoxLeft || 0) + pad, right = Math.ceil(m.actualBoundingBoxRight || m.width) + pad;
    const up = Math.ceil(m.actualBoundingBoxAscent || fontPx) + pad, down = Math.ceil(m.actualBoundingBoxDescent || 0) + pad;
    const W = Math.max(2, left + right), H = Math.max(2, up + down);
    let g = { loops: [] as Pt[][], holes: [] as boolean[] };
    if (ch.trim()) {
      const c = document.createElement("canvas");
      c.width = W; c.height = H;
      const ctx = c.getContext("2d", { willReadFrequently: true })!;
      ctx.fillStyle = "#000"; ctx.fillRect(0, 0, W, H);
      ctx.fillStyle = "#fff"; ctx.font = fontCss(fontPx); ctx.textBaseline = "alphabetic";
      ctx.fillText(ch, left, up);
      const img = ctx.getImageData(0, 0, W, H).data, val = new Float32Array(W * H);
      for (let i = 0; i < W * H; i++) val[i] = img[i * 4];
      g = loopsInRust(val, W, H, mmPerPx, false);
      // Bild-Ursprung → Schriftzug: Grundlinie bei y = 0, Zeichen-Anfang bei x
      const ox = (x - left) * mmPerPx, oy = -down * mmPerPx;
      g.loops = g.loops.map(l => l.map(q => ({ x: q.x + ox, y: q.y + oy })));
    }
    raw.push(g);
    x += m.width + lsPx;
  }
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  for (const g of raw) for (const l of g.loops) for (const q of l) {
    minX = Math.min(minX, q.x); maxX = Math.max(maxX, q.x); minY = Math.min(minY, q.y); maxY = Math.max(maxY, q.y);
  }
  if (!isFinite(minX)) return raw.map(() => ({ loops: [], holes: [], width: 0, height: 0 }));
  return raw.map(g => ({ loops: g.loops.map(l => l.map(q => ({ x: q.x - minX, y: q.y - minY }))), holes: g.holes, width: maxX - minX, height: maxY - minY, baseline: -minY }));
}

/** traceGlyphs mit geladener Schrift; null bei Einzellinien-Schrift (die hat keine Flächen) */
export async function traceGlyphsWithFont(p: TextParams): Promise<TracedText[] | null> {
  const rf = await resolveFont(p.font, p.bold, p.italic);
  return rf.singleLine ? null : traceGlyphs(p, rf.css);
}

// =====================================================================
// DIALOG
// =====================================================================

/** Neuer Text an der Stelle "at" (Welt-Pixel, linke untere Ecke) */
/** Schrift für den nächsten neuen Text (Schriften testen) */
export function setNextTextFont(font: string) { lastParams = { ...lastParams, font }; }

export function openTextDialog(at: Pt) {
  showDialog({ ...lastParams }, (params, traced) => {
    insertText(params, traced, at.x, at.y, null);
  });
}

/** Vorhandenen Text bearbeiten (Doppelklick) */
export function editTextGroup(shape: any) {
  const st = app();
  const members = shape.groupId ? st.shapes.filter((s: any) => s.groupId === shape.groupId) : [shape];
  const b = groupBounds(members);
  if (members.some((m: any) => m.textPath)) { openTextOnPathEdit(members); return; } // Text auf Pfad hat sein eigenes Fenster
  const params: TextParams = { ...TEXT_DEFAULTS, ...shape.textData };
  showDialog(params, (p, traced) => {
    const ids = new Set(members.map((m: any) => m.id));
    st.shapes = st.shapes.filter((s: any) => !ids.has(s.id));
    insertText(p, traced, b ? b.minX : 0, b ? b.minY : 0, shape.millingMode);
  });
}

/** Formen eines Textes, linke untere Ecke bei (x0, y0) in Welt-Pixeln (auch für Seriennummern, serial.ts) */
export function textShapes(p: TextParams, traced: TracedText, x0: number, y0: number, mode: string | null,
  extra: Record<string, any> = {}): any[] {
  const groupId = extra.groupId || "text-" + newId();
  return traced.loops.map((loop, i) =>
    createPolyline(
      loop.map(q => ({ x: x0 + q.x * MM_TO_PIXEL, y: y0 + q.y * MM_TO_PIXEL })),
      traced.closed?.[i] ?? true,
      mode || "on-line",
      { ...extra, groupId, textData: { ...p } }
    )
  );
}

function insertText(p: TextParams, traced: TracedText, x0: number, y0: number, mode: string | null) {
  lastParams = { ...p };
  if (!traced.loops.length) return;
  const st = app();
  const shapes = textShapes(p, traced, x0, y0, mode);
  st.shapes = [...st.shapes, ...shapes];
  st.selectedShapeIds = shapes.map(s => s.id);
  updateDimensionInputs(null);
  redrawHook();
}

/** Fenster – ein Rust-Teil (src-ui/txtw.rs); hier nur die Schriftauswahl, das Umwandeln und die Einheiten */
function showDialog(initial: TextParams, onOk: (p: TextParams, t: TracedText) => void) {
  void loadRustUi().then(ui => ui!.text_open({
    t, initial, onOk, traceTextWithFont, smallStart, fmtLen, unitName, FALLBACK_FONT, TEXT_DEFAULTS,
    fontPicker: (el: HTMLElement, font: string, change: () => void) => createFontPicker(el, font, change)
  }));
}
