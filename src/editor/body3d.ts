/**
 * 3D-KÖRPER AUS DER SKIZZE (Extrudieren) – nur Rechnung (mit `npm test` prüfbar). Fenster: ui/bodyDialog.ts
 *
 * Ein Körper entsteht aus Schritten wie in einem CAD-Programm, der Reihe nach (Zeitleiste):
 *   join   Fläche der Profil-Formen von z0 bis z0 + h hochziehen und dazunehmen (h < 0 = nach unten)
 *   cut    dasselbe wegnehmen (Tasche, Loch, Absatz)
 * Die Profil-Formen bleiben in der Zeichnung und sind verbunden: ändert man die Skizze (oder ein Maß über die
 * Bedingungen), ändert sich der Körper beim nächsten Rechnen mit. Formen in Formen sind Löcher (wie beim Fräsen).
 *
 * Gerechnet wird „2,5D“: alles entlang Z, so wie eine Fräse arbeitet. Der Körper wird in Scheiben zerlegt
 * (zwischen allen vorkommenden Höhen); je Scheibe ergibt sich eine Fläche aus den Schritten, die sie überdecken,
 * in ihrer Reihenfolge. Gleiche Nachbarscheiben werden zusammengefasst. Maße in mm, z nach oben.
 */
import { type MultiPolygon } from "polygon-clipping";
import { type Shell } from "../view3d/solid.ts";
import { rustNow } from "../wasm/rustNow.ts";

/** Auftrag für Rust: nur die Felder, die body3d.rs liest */
const featsJson = (feats: EvalFeat[]) => JSON.parse(JSON.stringify(feats.map(f => ({ op: f.op, z0: f.z0, z1: f.z1, region: f.region, ...(f.edge ? { edge: f.edge } : {}) }))));
/** Scheiben, Rauminhalt, Oberkante und Fräsplan in einem Zug (body3d.rs, sofort als WebAssembly) */
function bodyNow(feats: EvalFeat[]): { slabs: Slab[]; volume: number; top: number; plan: MillPlan } {
  const r = rustNow<{ slabs: Slab[]; volume: number; top: number; plan: MillPlan; error?: string }>("body3d_check", { job: { feats: featsJson(feats) } });
  if (!r || r.error || !Array.isArray(r.slabs)) throw new Error(r?.error ?? "body3d_check: Rust (WebAssembly) is not available");
  return r;
}

export type FeatOp = "join" | "cut";
/** Kante oben am Schritt: Fase (45°) oder Rundung, Größe in mm (Aufbauen: obere Außenkante, Ausschneiden: Rand der Öffnung) */
export interface Edge { kind: "chamfer" | "round"; size: number }
/** Gespeichert an der ersten Profil-Form (s.feat3d), seq = Reihenfolge in der Zeitleiste */
export interface Feature { id: string; seq: number; op: FeatOp; z0: number; h: number; profile: string[]; off?: boolean; edge?: Edge }
export interface EvalFeat { op: FeatOp; z0: number; z1: number; region: MultiPolygon; edge?: Edge }
export interface Slab { z0: number; z1: number; region: MultiPolygon }

/** Von–bis in mm (unten zuerst) */
export function zRange(f: { z0: number; h: number }): [number, number] {
  return f.h >= 0 ? [f.z0, f.z0 + f.h] : [f.z0 + f.h, f.z0];
}

const area = (mp: MultiPolygon) => {
  let a = 0;
  for (const poly of mp) poly.forEach((r, i) => {
    let s = 0;
    for (let k = 0, j = r.length - 1; k < r.length; j = k++) s += r[j][0] * r[k][1] - r[k][0] * r[j][1];
    a += (i === 0 ? 1 : -1) * Math.abs(s / 2);
  });
  return a;
};
export const regionArea = area;

/** Scheiben gleicher Fläche von unten nach oben (mit Kanten) – rechnet nur Rust (body3d.rs) */
export const slabs = (feats: EvalFeat[]): Slab[] => bodyNow(feats).slabs;

/** Dreiecke des Körpers (für Anzeige und STL) – rechnet nur Rust (solid.rs) */
export function bodyShells(feats: EvalFeat[]): Shell[] {
  const r = rustNow<Shell[] | { error: string }>("solid_check", { job: { op: "body", feats: featsJson(feats) } });
  if (!Array.isArray(r)) throw new Error(r?.error ?? "solid_check: Rust (WebAssembly) is not available");
  return r;
}

/** Rauminhalt in mm³ (für Anzeige und Tests) – rechnet nur Rust */
export const volume = (feats: EvalFeat[]): number => bodyNow(feats).volume;

/** Oberste Höhe des Körpers (für den Vorschlag „Ausschneiden ab Oberkante“), 0 ohne Körper – rechnet nur Rust */
export const topOf = (feats: EvalFeat[]): number => bodyNow(feats).top;

// ---------------------------------------------------------------------
// Fräsen aus dem Körper (von oben, Oberkante des Körpers = Z 0 = Material-Oberseite)
// ---------------------------------------------------------------------

/**
 * Eine Fräs-Form: Ring in mm (geschlossen, ohne Wiederholung des ersten Punkts), Art und Tiefe ab Oberkante (positiv)
 *   outside  Außenkontur, volle Höhe (Teil ausschneiden) – oder Insel einer Tasche (islandOf), dann deren Tiefe
 *   inside   Durchbruch, volle Höhe
 *   pocket   Tasche bis zur Tiefe (key: Kennung, auf die sich ihre Inseln beziehen)
 * Inseln gelten nur für ihre eigene Tasche (cam.ts: islandFor). So bleibt bei Stufen nichts falsch stehen: eine Insel der
 * tiefen Tasche ist für die flachere Tasche darüber keine.
 */
export interface MillOp {
  mode: "outside" | "inside" | "pocket" | "chamfer"; depth: number; ring: [number, number][]; key?: string; islandOf?: string;
  /** chamfer: Fasenbreite (mm) und Seite: +1 außen an der Kontur (Kante eines Aufbaus), -1 innen (Rand einer Öffnung) */
  width?: number; side?: number;
}
/**
 * Hinweise: inner = Ausschnitt erreicht die Oberkante nicht (von oben nicht fräsbar, wird aufgefüllt), raised = Erhebungen,
 * rounds = Rundungen (nur im Körper, nicht gefräst), edgeLow = Fasen unterhalb der Oberkante (nicht gefräst)
 */
export interface MillPlan { ops: MillOp[]; height: number; bottom: number; inner: number; raised: number; rounds: number; edgeLow: number }

/** Fräsplan aus dem Körper – rechnet nur Rust (body3d.rs) */
export const millPlan = (feats: EvalFeat[]): MillPlan => bodyNow(feats).plan;
