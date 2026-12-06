/**
 * GEMEINSAMER ZUSTAND DES ZEICHEN-EDITORS
 *
 * - app():     der Haupt-Zustand aus main.ts (Formen, Auswahl, Zoom)
 * - options:   Einstellungen der Werkzeuge (Fang, Raster, Ecken-Radius, Polygon-Ecken, Werkzeug-Ansicht)
 * - Umrechnung Bildschirm <-> Welt
 */
import { MM_TO_PIXEL } from "../shapeTransform";
import { fmtLen } from "../units";

export type ToolName = "select" | "pan" | "line" | "rect" | "ellipse" | "polygon" | "arc" | "text" | "measure" | "tab" | "node" | "pen" | "dim" | "trim" | "star" | "slot" | "ring" | "arcCenter" | "lineDim" | "corner" | "extend" | "constrain" | "circle";

export function app(): any {
  return (window as any).cncState;
}

export const options = {
  snapObjects: true,   // an Punkten/Mittelpunkten einrasten
  snapGrid: false,     // am Raster einrasten
  gridStep: 1,         // Raster-Fang in mm
  rectRadius: 0,       // Eckenradius für Rechtecke in mm
  polygonSides: 6,     // Ecken für das Polygon-Werkzeug
  starTips: 5,         // Zacken für das Stern-Werkzeug
  starInner: 50,       // Innenradius des Sterns in % vom Außenradius
  ringWall: 5,         // Wandstärke für das Ring-Werkzeug in mm
  cornerSize: 3,       // Werkzeug „Ecke“: Radius bzw. Fasenlänge in mm
  cornerChamfer: false, // Werkzeug „Ecke“: Fase statt Rundung
  conKind: "h",        // Werkzeug „Bedingung“: Art (h, v, par, perp, eq, len, coin)
  ortho: false,        // Ortho (F8): vom letzten Punkt aus nur waagerecht oder senkrecht
  showTools: true,     // Fräserbreite + Werkzeug-Marken auf der Zeichenfläche zeigen
  rust2d: true,        // Zeichnen über die Grafikkarte aus Rust (view2dRust.ts, src-ui); aus = bisheriges Zeichnen. Fenster immer Rust
  rustV: 1             // 1 = Standard „Rust an“ schon übernommen (ältere Einstellungen hatten rust2d: false gespeichert)
};

const OPTIONS_KEY = "cnc_craft_editor_options";

export function loadOptions() {
  try {
    const raw = localStorage.getItem(OPTIONS_KEY);
    if (raw) {
      const o = JSON.parse(raw);
      // Rust ist seit 12/2026 Standard: einmal einschalten, danach gilt wieder die eigene Wahl
      if (o && typeof o === "object" && o.rustV !== 1) { o.rust2d = true; o.rustV = 1; }
      Object.assign(options, o);
    }
  } catch { /* egal - Standardwerte bleiben */ }
}

export function saveOptions() {
  try { localStorage.setItem(OPTIONS_KEY, JSON.stringify(options)); } catch { /* egal */ }
}

export function bedSizeMm(): { w: number; h: number } {
  const wIn = document.getElementById("bed-w") as HTMLInputElement | null;
  const hIn = document.getElementById("bed-h") as HTMLInputElement | null;
  return {
    w: wIn ? parseFloat(wIn.value) || 300 : 300,
    h: hIn ? parseFloat(hIn.value) || 300 : 300
  };
}

/** Welt-Pixel -> Bildschirm-Pixel im Canvas */
export function toScreen(x: number, y: number): { x: number; y: number } {
  const st = app();
  const bedH = bedSizeMm().h * MM_TO_PIXEL;
  return { x: x * st.scale + st.offsetX, y: (bedH - y) * st.scale + st.offsetY };
}

/** Bildschirm-Pixel im Canvas -> Welt-Pixel */
export function toWorld(sx: number, sy: number): { x: number; y: number } {
  const st = app();
  const bedH = bedSizeMm().h * MM_TO_PIXEL;
  return { x: (sx - st.offsetX) / st.scale, y: bedH - (sy - st.offsetY) / st.scale };
}

/** Ein paar Bildschirm-Pixel in Welt-Pixel umrechnen (für Fang- und Klick-Toleranzen) */
export function screenDist(px: number): number {
  return px / app().scale;
}

/** Länge (in Zeichen-Pixeln) als Zahl in der gewählten Einheit – mm oder Zoll (units.ts). Die Einheit dazu: unitName() */
export function fmtMm(px: number, digits = 2): string {
  return fmtLen(px / MM_TO_PIXEL, digits);
}
