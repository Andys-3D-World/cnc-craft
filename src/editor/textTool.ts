/**
 * TEXT-WERKZEUG: Text in fräsbare Konturen umwandeln. Rechnung, Einfügen und Bearbeiten liegen in Rust
 * (src-ui/texttool.rs), das Fenster in src-ui/txtw.rs, die Kanten in imagetrace.rs. Hier bleiben die Typen,
 * die Vorgaben, die Schrift-Wahl und textShapes (auch für den Knoten-Editor ohne Fenster) und was Rust braucht.
 *
 * Schriften: mitgelieferte freie Schriften, jede Systemschrift oder eine eigene Datei (fonts.ts).
 * Einzellinien-Schrift: eigener Weg über offene Linien (singleLine.ts).
 * Doppelklick auf einen Text (Auswahl-Werkzeug) öffnet ihn wieder zum Bearbeiten.
 */
import { app } from "./editorState";
import { Pt, createPolyline, groupBounds, newId, MM_TO_PIXEL } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { rustNowRaw } from "../wasm/rustNow";
import { smallStart } from "../rustSmallPaint";
import { rustUiNow } from "../rustUi";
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
  widthMm?: number;      // feste Breite, längere Zeilen brechen um (0 = aus)
}

export const TEXT_DEFAULTS: TextParams = {
  text: "CNC Craft",
  font: FALLBACK_FONT,
  heightMm: 20,
  bold: false,
  italic: false,
  align: "left",
  lineSpacing: 170,
  letterSpacing: 0,
  widthMm: 0
};

let redrawHook: () => void = () => {};

export function setTextRedraw(fn: () => void) { redrawHook = fn; }

export interface TracedText {
  loops: Pt[][]; holes: boolean[]; width: number; height: number;
  closed?: boolean[]; // nur Einzellinien-Schrift: offene Linien (fehlt = alle geschlossen)
  baseline?: number;  // Höhe der Grundlinie über der Unterkante (Text auf Pfad)
  glyphOf?: number[]; // nur Einzellinien-Schrift: zu welchem Zeichen gehört die Linie (Text auf Pfad)
}

/** Ergebnis inkl. Hinweis, ob die gewünschte Schrift fehlte (dann Ersatzschrift) */
export interface TextResult { traced: TracedText; missing: boolean; }

function host() {
  return {
    app, groupBounds, updateDimensionInputs, rustNowRaw, smallStart, t, FALLBACK_FONT,
    createFontPicker, openTextOnPathEdit, fmtLen, unitName, TEXT_DEFAULTS, traceTextWithFont, textShapes,
    redraw: () => redrawHook()
  };
}
const ui = () => {
  const u = rustUiNow();
  if (!u) throw new Error("text outlines: no answer from Rust (WebAssembly)");
  return u;
};

/** Schrift laden (mitgeliefert/System/Datei) und Text in Konturen umwandeln */
export async function traceTextWithFont(p: TextParams): Promise<TextResult> {
  const rf = await resolveFont(p.font, p.bold, p.italic);
  if (rf.singleLine) return { traced: await traceSingleLine(p), missing: false };
  return { traced: traceText(p, rf.css), missing: rf.missing };
}
/** Text → Konturen in mm, Y nach oben, Nullpunkt = linke untere Ecke der Umriss-Box */
export function traceText(p: TextParams, cssFamily = p.font): TracedText {
  return ui().text_trace(host(), p, cssFamily);
}
/** Jeden Buchstaben einzeln, an seiner Stelle im Schriftzug (Namen-Generator, Text auf Pfad) */
export function traceGlyphs(p: TextParams, cssFamily = p.font): TracedText[] {
  return ui().text_glyphs(host(), p, cssFamily);
}
/** traceGlyphs mit geladener Schrift; null bei Einzellinien-Schrift (die hat keine Flächen) */
export async function traceGlyphsWithFont(p: TextParams): Promise<TracedText[] | null> {
  const rf = await resolveFont(p.font, p.bold, p.italic);
  return rf.singleLine ? null : traceGlyphs(p, rf.css);
}

/** Schrift für den nächsten neuen Text (Schriften testen) */
export function setNextTextFont(font: string) { rustUiNow()?.text_next_font(host(), font); }

/** Neuer Text an der Stelle "at" (Welt-Pixel, linke untere Ecke) */
export function openTextDialog(at: Pt) { rustUiNow()?.text_tool_open(host(), at); }

/** Vorhandenen Text bearbeiten (Doppelklick) */
export function editTextGroup(shape: any) { rustUiNow()?.text_tool_edit(host(), shape); }

/** Formen eines Textes, linke untere Ecke bei (x0, y0) in Welt-Pixeln (auch für Seriennummern, serial.ts, und den Text-Knoten) */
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
