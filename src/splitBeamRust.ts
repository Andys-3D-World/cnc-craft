/**
 * TEILEN FÜR LASER UND PLASMA – nur in Rust (src-tauri/src/splitbeam.rs, im Fenster als WebAssembly)
 * (Geometrie des Teilens: seamSplit.ts / splitpieces.rs, Betten und Fenster: splitJob.ts)
 *
 * LASER: Eine Ebene ist „Linie“, „Füllen“ oder „Füllen + Linie“ – ob sie durchschneidet, steht nirgends. Deshalb:
 *   - Umriss sind die geschlossenen Formen der SCHNEID-EBENEN. Die wählt man im Fenster an; ohne Auswahl gilt die
 *     kräftigste Ebene mit Linie (Leistung × Durchgänge ÷ Geschwindigkeit), auf der eine geschlossene Form liegt.
 *   - Alles andere ist Gravur: Flächen (Füllen) werden an der Stück-Kante abgeschnitten, Linien ebenso.
 *   - Der Laser fährt genau auf der Linie. Der gemessene Schnittspalt wird an der Fuge ausgeglichen.
 * PLASMA schneidet immer durch: Umriss sind alle geschlossenen Formen mit „Außen“ oder „Innen“.
 * Rust liefert die Schneid-Ebenen, die Werte je Form (Schnitt, Füllen, Linie, Schnittspalt, Randabstand) und den
 * Fingerabdruck. Ohne brauchbare Antwort gibt es einen Fehler – das Fenster rechnet nicht selbst.
 */
import { rustOnly } from "./wasm/rustNow";
import { activeLayer, getLayers, laserSettings } from "./laserLayers";
import { activeCut, getCuts, plasmaSettings } from "./plasmaCuts";
import { BEAM_MODES, beamProbe, type BeamInfo, type SplitOptions, type SplitSetup } from "./seamSplit";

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
export interface CutLayerChoice { id: string; name: string; color: string; on: boolean }
export interface BeamAnswer { cutLayers: { list: CutLayerChoice[]; auto: boolean } | null; beams: (BeamInfo | null)[]; fingerprint: string; probeBeams?: (BeamInfo | null)[] }

/** Rusts Antwort für diese Formen (splitbeam.rs, split_beam_check); beams[i] gehört zu shapes[i], probeBeams[i] zu probes[i] */
export function beamsNow(kind: "laser" | "plasma", shapes: any[], setup: Pick<SplitSetup, "cutLayers"> | null, probes: unknown[] = []): BeamAnswer {
  return rustOnly<BeamAnswer>("split_beam_check", { job: { ...beamJob(kind, shapes, setup), ...(probes.length ? { probes: json(probes) } : {}) } }, "splitBeam " + kind,
    (r: unknown) => r, (r: any) => !!r && Array.isArray(r.beams) && r.beams.length === shapes.length && typeof r.fingerprint === "string"
      && (!probes.length || (Array.isArray(r.probeBeams) && r.probeBeams.length === probes.length)));
}

/** Laser: Schneid-Ebenen zum Anhaken (ohne Auswahl die kräftigste Ebene mit Linie) */
export const laserCutLayers = (shapes: any[], setup: Pick<SplitSetup, "cutLayers"> | null): { list: CutLayerChoice[]; auto: boolean } =>
  beamsNow("laser", shapes, setup).cutLayers ?? { list: [], auto: true };

/**
 * Einstellungen fürs Teilen mit Laser oder Plasma: die Werte je Form aus Rust, in einem Auftrag zusammen mit allen
 * Probe-Formen, die das Teilen abfragt (beamProbe je Form und Bearbeitung). Eine andere Form gibt es nicht – sonst Fehler.
 */
export function beamSplitOptions(kind: "laser" | "plasma", shapes: any[], setup: Pick<SplitSetup, "cutLayers"> | null, bed: { w: number; h: number }): SplitOptions {
  const probes = new Map<string, unknown>();
  for (const s of shapes) {
    if (!s || s.keepOut) continue;
    for (const m of new Set([...BEAM_MODES, s.millingMode || "outside"])) { const p = beamProbe(s, m); probes.set(JSON.stringify(p), p); }
  }
  const keys = [...probes.keys()], a = beamsNow(kind, shapes, setup, [...probes.values()]);
  const byShape = new Map(shapes.map((s, i) => [s, a.beams[i]])), byProbe = new Map(keys.map((k, i) => [k, a.probeBeams?.[i] ?? null]));
  const beam = (s: any): BeamInfo | null => {
    if (byShape.has(s)) return byShape.get(s)!;
    const k = JSON.stringify(s);
    if (byProbe.has(k)) return byProbe.get(k)!;
    throw new Error("splitBeam: shape not asked from Rust");
  };
  return { bed, radiusOf: () => 0, kind, beam };
}
