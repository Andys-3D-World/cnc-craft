/**
 * ARC FITTING – kurze G1-Stücke zu echten Bögen G2/G3 zusammenfassen (Nachbearbeitung des fertigen Fräs-G-Codes)
 *
 * Runde Bahnen bestehen aus vielen kleinen Geraden. Bei hohem Vorschub kommt die Maschine mit dem Lesen und Abbremsen
 * nicht nach und stottert. Ein Bogen ist eine Zeile und fährt gleichmäßig.
 *
 * Es wird nur zusammengefasst, was sicher gleich bleibt:
 *  - nur Zeilen der Form „G1 X… Y…“, dazwischen nichts (kein Z, keine Kommentare, keine andere Zeile)
 *  - ein neues F beendet die Kette: die Zeile mit F darf nur am Anfang eines Bogens stehen (Vorschub in Kurven bleibt)
 *  - nur G17, G21 und G90; sonst bleibt der Rest des Programms unverändert
 *  - mindestens MIN_SEGS Stücke, nicht gerade, gleichbleibende Drehrichtung, höchstens MAX_SWEEP Grad je Bogen
 *  - Abstand zwischen alter Bahn und Bogen nirgends größer als die Toleranz (Ecken, Kantenmitten, Lot auf die Kante)
 *
 * Gerechnet wird nur in Rust (src-tauri/src/arcfit.rs; App: post_arcfit, sonst sofort als WebAssembly).
 * Reihenfolge in cam.ts: NACH der Vorschub-Anpassung und den Nachmess-Punkten. Bei eingeschalteter Drehachse gar nicht:
 * dort wird Y zum Winkel, ein Bogen wäre auf der Maschine kein Bogen mehr. Nur Fräse (am Laser hängt die Leistung
 * an den Zeilen). Die Höhenkarte zerlegt Bögen beim Senden wieder in Geraden – das bleibt korrekt.
 */
import { rustNow } from "./wasm/rustNow.ts";
export const ARC_TOL_DEFAULT = 0.01;
export const ARC_TOL_MIN = 0.001;
export const ARC_TOL_MAX = 0.1;
export const clampArcTol = (v: number) => Math.max(ARC_TOL_MIN, Math.min(ARC_TOL_MAX, v));

/** Einstellung (rechte Seite → Fräsparameter), Standard aus */
export const arcFit = { on: false, tol: ARC_TOL_DEFAULT };
const KEY = "cnc_craft_arc_fit";
export function loadArcFit() {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return;
    const o = JSON.parse(raw);
    if (typeof o.on === "boolean") arcFit.on = o.on;
    if (Number.isFinite(+o.tol) && +o.tol > 0) arcFit.tol = clampArcTol(+o.tol);
  } catch { /* Standardwerte */ }
}
export function saveArcFit() {
  try { localStorage.setItem(KEY, JSON.stringify(arcFit)); } catch { /* egal */ }
}

function arcNow<T>(args: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("arcfit_parts", args);
  if (r === null) throw new Error(`arcfit_parts ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}

interface Pt { x: number; y: number }
export interface ArcFitResult { gcode: string; before: number; after: number; arcs: number }


/** G1-Ketten, die auf einem Bogen liegen, zu G2/G3 – rechnet nur Rust (arcfit.rs, sofort als WebAssembly) */
export const fitArcs = (gcode: string, tolerance: number = ARC_TOL_DEFAULT): ArcFitResult => arcNow({ op: "gcode", gcode, tol: tolerance });

/** Linienzug als Geraden und Bögen: pts[i] → pts[i+1] mit Wölbung bulges[i] (0 = Gerade; tan(Winkel/4), + = gegen den Uhrzeigersinn) – Rust */
export const fitPathArcs = (pts: Pt[], closed: boolean, tol: number): { pts: Pt[]; bulges: number[] } =>
  arcNow({ op: "path", pts: pts.map(p => ({ x: p.x, y: p.y })), closed, tol });

/** Ist der geschlossene Linienzug ein Kreis (z. B. ein Loch aus vielen Punkten)? Alle Ecken auf einem Kreis, mindestens 20 – Rust */
export const fitCircle = (pts: Pt[], tol: number): { cx: number; cy: number; r: number } | null =>
  arcNow<{ c: { cx: number; cy: number; r: number } | null }>({ op: "circle", pts: pts.map(p => ({ x: p.x, y: p.y })), tol }).c;
