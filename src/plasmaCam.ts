/**
 * PLASMA-G-CODE – der G-Code selbst entsteht nur in Rust (plasmagcode.rs, Auftrag aus plasmaJob.ts). Hier bleiben die
 * Planung je Form (planShape: Spalt, Richtung, Startecke, Anfahrbahn – Rust prüft sie, cutplan.rs), das Zeichnen der
 * Anfahrbahnen und generatePlasmaGcode als Aufruf von Rust. So entsteht das Programm:
 *
 * Pro Kontur:
 *   1. Schnittspalt-Ausgleich: außen um Spalt/2 nach außen, innen (Löcher) nach innen,
 *      "auf Linie" und offene Linien ohne Versatz (wie die Bahn-Korrektur beim Fräsen)
 *   2. Richtung: Teile im Uhrzeigersinn, Löcher gegen den Uhrzeigersinn
 *      (bei üblichem Gasdrall liegt die saubere Schnittkante dann am Teil)
 *   3. Startpunkt an einer Ecke (dort sieht man den Ansatz am wenigsten)
 *   4. Anfahrbahn (Lead-in) vom Abfall her: außen von außen, bei Löchern aus dem Loch
 *   5. Einstechen: auf Einstechhöhe, Brenner an (M3), warten, auf Schneidhöhe, schneiden
 *   6. Überlauf am Ende, auf Wunsch Ausfahrbahn in den Abfall, Brenner aus (M5), hoch auf Sicherheitshöhe
 *
 * Höhenregelung (THC):
 *   - externe Box: nach dem Einstechen (Maschine steht ohnehin) über M8/M7 freigeben,
 *     nach M5 mit M9 sperren. Mitten im Schnitt wird nicht geschaltet – M7/M8/M9 lassen
 *     GRBL kurz anhalten, das gäbe eine Delle.
 *   - grblHAL-Plasma-Plugin: M63 P2 / M62 P2 schalten bewegungs-synchron, ohne Anhalten.
 *     Damit wird die THC kurz vor Konturende gesperrt (Anti-Dive: der Brenner taucht
 *     sonst beim Abbremsen ins Blech, weil die Lichtbogenspannung steigt).
 *   - Kleine Löcher: ohne THC und langsamer (sauberere Löcher, kein Abtauchen).
 *
 * Reihenfolge: Schnitte in Listen-Reihenfolge; darin offene Linien, dann geschlossene
 * Konturen von klein nach groß (Löcher vor dem Teil – sonst fällt das Teil vorher heraus).
 * Mit "Reihenfolge optimieren": innerhalb eines Schnitts die Reihenfolge mit den kürzesten
 * Leerfahrten, Löcher weiter vor ihrem Teil, Einstichpunkte unverändert (siehe cutOrder.ts).
 */
import { MM_TO_PIXEL, shapeToPaths, Pt } from "./shapeTransform";
import { offsetPolygon } from "./polyOffset";
import { plasmaSettings, PlasmaCut } from "./plasmaCuts";
import { t } from "./i18n/i18n";
import { finishPlanRecord, notePlasmaPlan, plain, planRecording, shapeCutData, startPlanRecord } from "./planRust";
import { rustNow, rustOnly } from "./wasm/rustNow";
import { plasmaJob } from "./plasmaJob";

export const AVOID_MARGIN = 5; // mm Abstand der Leerfahrt-Umwege zu ausgeschnittenen Teilen

export interface PlasmaPlan {
  pts: Pt[];          // Kontur in Schneid-Richtung, beginnt am Startpunkt (mm)
  closed: boolean;
  lead: Pt | null;    // Einstichpunkt der Anfahrbahn (mm) – null = direkt auf der Kontur
  over: Pt[];         // Überlauf-Punkte nach dem Schließen
  out: Pt | null;     // Ende der Ausfahrbahn im Abfall (mm) – null = keine
  area: number;
  hole: boolean;      // Innenkontur (Loch)
  size: number;       // größte Ausdehnung der Kontur in mm
  runs: Pt[][] | null; // mit Haltestegen: Schneid-Stücke (dazwischen Brenner aus, neu einstechen)
}

interface ShapePlan { plans: PlasmaPlan[]; tooSmall: boolean; leadShort: boolean; dirByHand?: boolean; startInTab?: boolean }

/**
 * Was mit einer Form geschieht (plasmaSpot.ts): schneiden, nur die Mitte ankörnen (dann der Punkt in mm) oder auslassen.
 */
export function shapeOp(shape: any): { op: "cut" | "skip" } | { op: "spot"; at: Pt } {
  const paths = shapeToPaths(shape).filter(p => p.pts.length >= 2);
  // entschieden wird nur in Rust (plasmaspot.rs); ohne brauchbare Antwort wird nicht gezündet, der Job wird nicht gebaut
  const r = rustNow<any[]>("plasma_spot_check", { calls: [["shapeOp", { plasmaOp: shape.plasmaOp, millingMode: shape.millingMode }, paths, plasmaSettings.spotMax * MM_TO_PIXEL]] })?.[0];
  if (r?.op === "cut" || r?.op === "skip") return { op: r.op };
  if (r?.op === "spot" && Number.isFinite(r.at?.x) && Number.isFinite(r.at?.y)) return { op: "spot", at: { x: r.at.x / MM_TO_PIXEL, y: r.at.y / MM_TO_PIXEL } };
  throw new Error("plasma spot: no usable answer from Rust (WebAssembly)");
}

// ---------------------------------------------------------------------
// Planung (mit Zwischenspeicher – wird auch fürs Zeichnen benutzt)
// ---------------------------------------------------------------------

const cache = new WeakMap<object, { sig: string; plan: ShapePlan; input: unknown }>();

function sigOf(shape: any, cut: PlasmaCut): string {
  let a = 0, b = 0;
  const pts = shape.points || [];
  for (let i = 0; i < pts.length; i++) { a += pts[i].x * (i % 7 + 1); b += pts[i].y * (i % 5 + 1); }
  return [shape.type, shape.millingMode, shape.x, shape.y, shape.w, shape.h, shape.midX, shape.midY, pts.length,
    a.toFixed(3), b.toFixed(3), cut.kerf, cut.leadIn, cut.leadOut, plasmaSettings.overcut, cut.leadOut > 0 ? plasmaSettings.smallHole : 0,
    shape.tabMode, shape.tabN, shape.tabLen, JSON.stringify(shape.tabPts || []), shape.cutStart, shape.cutDir].join("|");
}

export function planShape(shape: any, cut: PlasmaCut): ShapePlan {
  const sig = sigOf(shape, cut);
  let c = cache.get(shape);
  if (!c || c.sig !== sig) {
    const input = planInput(shape, cut);
    // geplant wird nur in Rust (cutplan.rs, im Fenster als WebAssembly)
    const plan = rustOnly<ShapePlan>("plan_check", { job: { plasma: [input], laser: [] } }, "plasmaPlan", (r: any) => r?.plasma?.[0], (x: any) => !!x && Array.isArray(x.plans));
    c = { sig, plan, input };
    cache.set(shape, c);
  }
  // beim Erzeugen des G-Codes: für den festgehaltenen Test merken (planRust.ts)
  if (planRecording()) notePlasmaPlan(c.input, c.plan);
  return c.plan;
}

/** Womit Rust plant: die Bahnen der Form in mm, bei Konturen dazu die um den halben Schnittspalt versetzten Schleifen */
function planInput(shape: any, cut: PlasmaCut): unknown {
  const mode = shape.millingMode || "outside";
  const paths: { closed: boolean; pts: Pt[]; loops: Pt[][] | null }[] = [];
  for (const path of shapeToPaths(shape)) {
    if (path.pts.length < 2) continue;
    const pts = path.pts.map(p => ({ x: p.x / MM_TO_PIXEL, y: p.y / MM_TO_PIXEL }));
    if (!path.closed || mode === "on-line") { paths.push({ closed: path.closed, pts: plain(pts), loops: null }); continue; }
    let loops: Pt[][] = [pts];
    if (cut.kerf > 0) {
      try { loops = offsetPolygon(pts, (mode === "outside" ? 1 : -1) * (cut.kerf / 2), 0.02); } catch { loops = []; }
    }
    paths.push({ closed: true, pts: plain(pts), loops: loops.map(plain) });
  }
  return { cut: shapeCutData(shape), mode, kerf: cut.kerf, leadIn: cut.leadIn, leadOut: cut.leadOut, overcut: plasmaSettings.overcut, smallHole: plasmaSettings.smallHole, paths };
}

/**
 * Plasma-G-Code der Formen – gerechnet nur in Rust (plasmagcode.rs): Auftrag aus plasmaJob.ts, sofort als WebAssembly
 * (in der App fragt cam.ts dieselbe Rechnung über die Brücke). Nur Faltlinien: kein Programm, ein Hinweis.
 * Kann Rust nicht: Fehler mit dem Grund.
 */
export function generatePlasmaGcode(shapes: any[]): { gcode: string | null; warnings: string[] } {
  const folds = shapes.filter(s => s.foldLine).length;
  if (folds === shapes.length) return { gcode: null, warnings: folds ? [t("fold.plasmaSkipped", { n: folds })] : [] };
  // die Planung je Form (planShape) für tests/cutPlanRust.test.ts festhalten (planRust.ts)
  startPlanRecord();
  let job: ReturnType<typeof plasmaJob>;
  try { job = plasmaJob(shapes); } finally { finishPlanRecord(); }
  if ("no" in job) throw new Error("plasma G-code: " + job.no);
  const r = rustNow<{ gcode: string | null; warnings: { key: string; p: [string, string][] }[] }>("plasma_generate", { job });
  if (!r || !Array.isArray(r.warnings)) throw new Error("plasma G-code: no answer from Rust (WebAssembly)");
  return { gcode: r.gcode, warnings: r.warnings.map(w => t(w.key, Object.fromEntries(w.p))) };
}
