/**
 * PLANFRÄSEN (Rohteil beidseitig planen gegen Verzug) – nur die Fräsbahn
 *
 * Holz, Kunststoff und Alu-Platten haben innere Spannungen. Nimmt ein großer 3D-Job viel Material
 * von nur einer Seite weg, wirft sich das Teil. Abhilfe: vorher beide Seiten gleich viel planen.
 * Ablauf (Assistent ui/facingDialog.ts): Seite 1 planen → Platte wenden, Z neu nullen → derselbe Job
 * noch einmal für Seite 2. Weil beide Seiten gleich tief geplant werden, ist es zweimal derselbe G-Code.
 *
 * Bahn: Zickzack-Zeilen über die ganze Fläche, in mehreren Tiefen. Jede Tiefe beginnt NEBEN dem Rohteil
 * (Fräsermitte einen Radius + 1 mm außerhalb) – dort taucht der Fräser ins Leere ein, ohne Rampe.
 * Die Zeilen laufen über den Rand hinaus, damit auch die Kanten ganz geplant sind.
 * Mit `bounds` (Opferplatte: das Bett) bleibt die Fräsermitte innerhalb dieser Grenzen – sonst führe sie über
 * die Endschalter hinaus. Der Radius ragt dann trotzdem bis an den Rand (bei Ø 30 mm also 15 mm weiter).
 * Gerechnet wird in Rust (src-wasm/facing.rs, Befehl facing_path). Werte, die keine Zahlen sind, oder keine Antwort
 * von Rust ergeben eine leere Bahn – dann gibt es keinen Auftrag (tests/facingRust.test.ts, feste Antworten).
 */
import { rustNow } from "./wasm/rustNow.ts";

export interface FacingParams {
  x0: number; y0: number;   // linke untere Ecke der Fläche (mm)
  w: number; h: number;     // Größe der Fläche (mm)
  depth: number;            // so viel wird je Seite abgenommen (mm, > 0)
  stepZ: number;            // Zustellung je Tiefe (mm)
  toolD: number;            // Fräser-Ø (mm)
  stepOver: number;         // seitliche Zustellung als Anteil vom Ø (0.1 … 0.9)
  feed: number; plunge: number;
  safeZ: number;
  dir: "x" | "y";           // Zeilen entlang X oder Y
  bounds?: { x0: number; y0: number; x1: number; y1: number }; // Fräsermitte bleibt hier drin (Bett)
}

export interface FacingResult { lines: string[]; passes: number; rows: number; length: number }

/** Werte, die JSON tragen kann (keine NaN/Unendlich/Texte) – sonst gibt es keine Bahn */
export function facingJsonOk(p: FacingParams): boolean {
  const fin = (v: unknown) => typeof v === "number" && Number.isFinite(v);
  const B = p.bounds;
  return [p.x0, p.y0, p.w, p.h, p.depth, p.stepZ, p.toolD, p.stepOver, p.feed, p.plunge, p.safeZ].every(fin)
    && (p.dir === "x" || p.dir === "y") && (B === undefined || (!!B && [B.x0, B.y0, B.x1, B.y1].every(fin)));
}

/** Fräsbahn (nur Bewegungen, ohne Kopf/Spindel). Leer bei unsinnigen Werten oder ohne Antwort von Rust. */
export function facingPath(p: FacingParams): FacingResult {
  try {
    const r = facingJsonOk(p) ? rustNow<FacingResult>("facing_path", { p }) : null;
    if (r && Array.isArray(r.lines) && r.lines.every(l => typeof l === "string") && [r.passes, r.rows, r.length].every(v => typeof v === "number")) return r;
  } catch { /* leer */ }
  return { lines: [], passes: 0, rows: 0, length: 0 };
}
