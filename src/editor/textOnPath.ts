/**
 * TEXT AUF PFAD – gerechnet nur in Rust (src-tauri/src/layoutops.rs, sofort als WebAssembly).
 *
 * Jeder Buchstabe wird als Ganzes auf die Kurve gesetzt und gedreht, nicht verbogen – so bleiben die Formen sauber.
 * Der Text läuft in Pfad-Richtung, „oben“ am Buchstaben zeigt nach links dazu. Einheiten: alles dieselbe (Welt-Pixel).
 */
import { rustNow } from "../wasm/rustNow.ts";

export interface P { x: number; y: number }

export interface Glyph { loops: P[][]; closed?: boolean[] }

export interface OnPathOptions {
  offset: number;                       // Versatz entlang des Pfads
  side: "above" | "below";              // Buchstaben stehen auf dem Pfad oder hängen darunter
  anchor: "start" | "center" | "end";   // welches Textstück am Pfad-Anfang (plus Versatz) liegt
  spacing: number;                      // zusätzlicher Buchstabenabstand
  distance: number;                     // Abstand zwischen Text und Pfad
  capHeight: number;                    // Höhe der Großbuchstaben (für „darunter“)
  baseline: number;                     // Höhe der Grundlinie in den Glyphen-Koordinaten
}

export interface OnPathResult {
  loops: { pts: P[]; closed: boolean }[];
  textLength: number;
  pathLength: number;
  overflow: boolean;                    // Text ragt über das Ende hinaus bzw. läuft einmal ganz herum
}

function layoutNow<T>(args: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("layout_parts", args);
  if (r === null) throw new Error(`layout_parts ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}
const xy = (pts: P[]) => pts.map(p => ({ x: p.x, y: p.y }));

/**
 * Pfad so ausrichten, dass der Text ohne Zutun lesbar ist. Geschlossen: im Uhrzeigersinn, Start ganz oben (so steht Text
 * oben auf einem Kreis richtig herum). Offen: von links nach rechts. flip dreht die Laufrichtung um.
 */
export const orientPath = (input: P[], closed: boolean, flip: boolean): P[] => layoutNow({ op: "orient", path: xy(input), closed, flip });

/** Buchstaben auf den (schon ausgerichteten) Pfad setzen */
export const layoutOnPath = (glyphs: Glyph[], path: P[], closed: boolean, o: OnPathOptions): OnPathResult =>
  layoutNow({ op: "layout", glyphs: glyphs.map(g => ({ loops: g.loops.map(xy), ...(g.closed ? { closed: [...g.closed] } : {}) })), path: xy(path), closed, o });
