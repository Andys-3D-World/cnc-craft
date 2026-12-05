/**
 * KLEINE VORSCHAUBILDER AUS RUST (Schalter „Rust“). Viele Fenster haben kleine Bilder (z. B. jeder Knoten im
 * Knoten-Editor). Eine eigene Grafikkarten-Fläche je Bild geht nicht: die Mac-App hält nur wenige, die älteste verliert
 * sonst ihre. Darum gibt es hier EINE gemeinsame, unsichtbare Rust-Fläche. Das Fenster malt mit Canvas-Befehlen gegen
 * eine Aufnahme (overlayRec.ts), Rust (View2d.paint in src-ui/lib.rs) malt sie auf die gemeinsame Fläche, und das
 * fertige Bild wird gleich danach in das 2D-Bild des Fensters kopiert. Geht Rust nicht, liefert begin() null – dann
 * malt das Fenster selbst wie bisher. Nur Anzeige.
 */
import { OverlayRec } from "./overlayRec";
import { options } from "./editor/editorState";
import { rustUiNow } from "./rustUi";

interface RustPainter { paint(width: number, height: number, dpr: number, bg: string, nums: Float64Array, strs: string): void; free?(): void }

let shared: { cv: HTMLCanvasElement; v: RustPainter } | null = null;
/** Rust ließ sich nicht starten: dann nicht bei jedem Bild neu versuchen */
let broken = false;
const rec = new OverlayRec();

function painter(): { cv: HTMLCanvasElement; v: RustPainter } | null {
  if (shared) return shared;
  if (broken) return null;
  const ui = rustUiNow();
  if (!ui?.View2d) return null;
  try {
    const cv = document.createElement("canvas");
    cv.width = cv.height = 1;
    const p = { cv, v: new ui.View2d(cv) as RustPainter };
    // Grafikkarte hat die Fläche verworfen: beim nächsten Bild eine neue
    cv.addEventListener("webglcontextlost", e => { e.preventDefault(); if (shared === p) shared = null; });
    shared = p;
    return p;
  } catch (e) {
    console.warn("Rust small pictures not available:", e);
    broken = true;
    return null;
  }
}

/** Aufnahme für ein Bild, oder null (Schalter aus / Rust geht nicht: selbst malen) */
export function smallBegin(): CanvasRenderingContext2D | null {
  if (!options.rust2d || !painter()) return null;
  rec.reset();
  return rec as unknown as CanvasRenderingContext2D;
}

/**
 * Aufnahme malen und in `target` kopieren (über das, was dort schon ist). Koordinaten der Aufnahme in CSS-Pixeln,
 * `target` hat schon seine Größe in Geräte-Pixeln (Breite = CSS-Breite × dpr). false = ging nicht.
 */
export function smallPaint(target: HTMLCanvasElement, dpr: number): boolean {
  const p = painter();
  const ctx = target.getContext("2d");
  if (!p || !ctx) return false;
  try {
    const w = Math.max(1, target.width), h = Math.max(1, target.height);
    if (p.cv.width !== w || p.cv.height !== h) { p.cv.width = w; p.cv.height = h; }
    p.v.paint(w, h, dpr, "", new Float64Array(rec.nums), rec.strs.join("\u0001"));
    // gleich kopieren: ohne preserveDrawingBuffer ist das Bild nach dieser Aufgabe weg
    ctx.save();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    ctx.drawImage(p.cv, 0, 0);
    ctx.restore();
    return true;
  } catch (e) {
    // ab jetzt wieder selbst malen (smallBegin liefert null), sonst ginge jedes Bild erneut schief
    console.warn("Rust small picture:", e);
    broken = true;
    try { shared?.v.free?.(); } catch { /* schon weg */ }
    shared = null;
    return false;
  }
}

/**
 * Ein Bild in `cv` malen: Anfang und Ende. ctx ist die Aufnahme (Rust) oder – Schalter aus / Rust geht nicht – das echte
 * 2D-Bild. Koordinaten wie bisher im Bild von cv; scale = Geräte-Pixel je Koordinate (1: Code malt schon in Pixeln von
 * cv.width). end() malt die Aufnahme und kopiert sie hinein; ging das schief, malt redraw gleich danach selbst.
 */
export function smallStart(cv: HTMLCanvasElement, scale: number, redraw: () => void): { ctx: CanvasRenderingContext2D; end: () => void; rust: boolean } {
  const real = cv.getContext("2d")!;
  const r = smallBegin();
  if (!r) return { ctx: real, end: () => {}, rust: false };
  real.save();
  real.setTransform(1, 0, 0, 1, 0, 0);
  real.clearRect(0, 0, cv.width, cv.height);
  real.restore();
  return { ctx: r, end: () => { if (!smallPaint(cv, scale)) queueMicrotask(redraw); }, rust: true };
}

