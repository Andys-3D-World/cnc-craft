/**
 * TEILEN FÜR LASER UND PLASMA IN RUST, MIT DEM TYPESCRIPT GEPRÜFT (src-tauri/src/splitbeam.rs)
 *
 * Welche Ebenen schneiden, was jede Form beim Teilen ist (Schnitt, Füllen, Linie, Schnittspalt, Randabstand) und der
 * Fingerabdruck: Rust rechnet es nach, das Fenster vergleicht – höchstens alle 2 Sekunden. Das Teilen benutzt die Werte
 * des Fensters. Vorschau im Browser und Tests: nichts wird geprüft.
 */
import { checkImport, importInApp } from "./importers/importRust";
import { activeLayer, getLayers, laserSettings } from "./laserLayers";
import { activeCut, getCuts, plasmaSettings } from "./plasmaCuts";
import { beamFingerprint, laserCutLayers, laserSplitOptions, plasmaSplitOptions } from "./splitBeam";
import type { SplitSetup } from "./seamSplit";

const json = (v: unknown) => JSON.parse(JSON.stringify(v === undefined ? null : v));
/** Formen ohne Bilddaten (nur der Überlauf des Bildes zählt) */
const lean = (shapes: any[]) => shapes.map(s => {
  const { img, ...rest } = s ?? {};
  return s && typeof s === "object" ? { ...json(rest), ...(img ? { img: { overscan: img.overscan } } : {}) } : s;
});

/** Was Rust braucht – der Zustand von Ebenen, Schnitten und Einstellungen, wie das Fenster ihn gerade hat */
export function beamJob(kind: "laser" | "plasma", shapes: any[], setup: Pick<SplitSetup, "cutLayers"> | null) {
  return json({
    kind, shapes: lean(shapes), setup, layers: getLayers(), activeLayer, laser: { kerf: laserSettings.kerf, scanOffsets: laserSettings.scanOffsets, avoidCut: laserSettings.avoidCut },
    cuts: getCuts(), activeCut, plasmaAvoid: !!plasmaSettings.avoidCut
  });
}

/** Was das Fenster rechnet: Schneid-Ebenen (Laser), je Form die Werte fürs Teilen, Fingerabdruck */
export function beamResult(kind: "laser" | "plasma", shapes: any[], setup: Pick<SplitSetup, "cutLayers"> | null, bed = { w: 300, h: 300 }) {
  const o = kind === "laser" ? laserSplitOptions(shapes, setup, bed) : plasmaSplitOptions(bed);
  return json({
    cutLayers: kind === "laser" ? laserCutLayers(shapes, setup) : null,
    beams: shapes.map(s => o.beam!(s)),
    fingerprint: beamFingerprint(kind, shapes, setup)
  });
}

let last = -Infinity;
/** Vergleich mit Rust (höchstens alle 2 s, wartet nicht) */
export function checkBeams(kind: string, shapes: any[], setup: Pick<SplitSetup, "cutLayers"> | null) {
  if (!importInApp() || (kind !== "laser" && kind !== "plasma") || shapes.length > 5000) return;
  const now = performance.now();
  if (now - last < 2000) return;
  last = now;
  checkImport("split_beam_check", { job: beamJob(kind, shapes, setup) }, beamResult(kind, shapes, setup));
}
