/**
 * MATERIAL-AUSSEHEN DER 3D-ANSICHTEN (Schalter „Rust“): Netze bekommen statt eines fertig gemalten Holzbildes nur
 * die Angaben zum Material; Rust (src-ui/look.rs) rechnet daraus auf der Grafikkarte dasselbe Aussehen wie das Rohteil
 * der Simulation – Maserung, Kernfarbe und Dunkler-nach-Tiefe an gefrästen Stellen, Sperrholz-Lagen, Glanz.
 * Ohne Rust zeigen diese Netze ihre Farbe. Nur Anzeige.
 */
import { options } from "../editor/editorState";
import { Material, isWoody, materialTile } from "../materialView";

/**
 * kind: 0 = nach Höhe (tiefer als `top` = gefräst), 1 = Schnittfläche/Seite, 2 = Oberfläche.
 * top = Oberkante (z), deep = so tief ist „ganz dunkel“, cyl = Radius (Drehachse: Höhe = Abstand von der Achse),
 * uvmm = Bild-Koordinaten × uvmm ergeben mm für die Maserung (sonst Lage x, y)
 */
export interface MeshLook { mat: Material; kind: 0 | 1 | 2; top?: number; deep?: number; cyl?: number; uvmm?: [number, number] }

/** Aussehen aus Rust statt gemalter Bilder? */
export const lookOn = (): boolean => !!options.rust2d;

const keys = new Map<string, number>();
/** Nummer der Material-Kachel (gleiches Material = gleiche Nummer) */
export function tileKey(m: Material): number {
  let k = keys.get(m.id);
  if (k === undefined) { k = keys.size + 1; keys.set(m.id, k); }
  return k;
}
export const tileOf = (m: Material): HTMLCanvasElement => materialTile(m);

const f = (c: number[]) => [c[0] / 255, c[1] / 255, c[2] / 255];
/** Angaben für Rust (look.rs Look) */
export function lookJson(l: MeshLook): string {
  const m = l.mat;
  return JSON.stringify({
    tile: tileKey(m), base: f(m.base), core: f(m.core ?? m.base), layers: f(m.layers ?? m.base),
    ply: m.kind === "plywood" ? 1.5 : 0, darken: m.core && !isWoody(m) ? 0.15 : 1, gloss: m.gloss ?? 0,
    top: l.top ?? 0, deep: l.deep ?? 1, kind: l.kind, cyl: l.cyl ?? 0, uvmm: l.uvmm ?? [0, 0]
  });
}
