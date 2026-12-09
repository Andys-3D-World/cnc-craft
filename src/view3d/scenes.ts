/**
 * 3D-SZENEN für den Betrachter
 *
 *  - Teile: alles, was durchgeschnitten wird (Laser: Linien-Ebenen ab 70 % Leistung, Fräse: außen/innen,
 *    Plasma: alles Geschlossene), wird zu Körpern mit der Materialdicke. Oben die Material-Oberfläche mit der
 *    Gravur (wie die Materialansicht), Schnittkanten beim Laser auf Holz/Leder/Karton angekohlt dunkel.
 *    Auf Wunsch die Restplatte mit den Löchern dazu, die Teile herausgehoben.
 *  - Zylinder: die Zeichnung um ein rundes Teil gewickelt (Drehachse).
 */
import type { MultiPolygon, Polygon } from "polygon-clipping";
import { Mesh } from "./viewer3d";
import { MM_TO_PIXEL, groupBounds, shapeToPaths } from "../shapeTransform";
import { Material, drawMaterialShapes, isWoody } from "../materialView";
import { isLaser, isPlasma } from "../machineMode";
import { layerForShape } from "../laserLayers";
import { circumference } from "../rotary";
import type { CarveResult } from "./carveSim";
import { carveSceneRust } from "./carveMesh.ts";
import { bodyRust, cylinderRust, partsRust, turnGridRust, type RustBody } from "./partsRust.ts";

type RGB = [number, number, number];
const col = (c: number[], k: number): RGB => [c[0] / 255 * k, c[1] / 255 * k, c[2] / 255 * k];

/** Wird diese Form durchgeschnitten? (gleiche Regel wie die Materialansicht) */
function isCut(s: any): boolean {
  if (s.type === "image") return false;
  if (isPlasma()) return true;
  if (isLaser()) { const l = layerForShape(s); return !!l && l.mode !== "fill" && l.power >= 70; }
  return s.millingMode === "outside" || s.millingMode === "inside";
}

/** Gravur für den Bereich b (mm) als durchsichtiges Bild – das Material darunter rechnet Rust (look.ts) */
function topTexture(shapes: any[], m: Material, b: { x0: number; y0: number; x1: number; y1: number }): HTMLCanvasElement {
  const w = b.x1 - b.x0, h = b.y1 - b.y0;
  const k = Math.min(8, 4096 / Math.max(w, h));             // Bildpunkte pro mm
  const tex = document.createElement("canvas");
  tex.width = Math.max(2, Math.round(w * k)); tex.height = Math.max(2, Math.round(h * k));
  const ctx = tex.getContext("2d")!;
  const scale = k / MM_TO_PIXEL;
  drawMaterialShapes(ctx, shapes, new Set(),
    x => (x - b.x0 * MM_TO_PIXEL) * scale, y => (b.y1 * MM_TO_PIXEL - y) * scale, scale, m);
  return tex;
}

/** Fläche (mehrere Polygone mit Löchern) zu einem Körper von z0 bis z1 – rechnet Rust (partsmesh.rs) */
export function extrude(mp: MultiPolygon, z0: number, z1: number, top: { tex?: HTMLCanvasElement; b: { x0: number; y0: number; x1: number; y1: number }; mat?: Material; surface?: number },
  side: RGB, bottom: RGB, offset: [number, number, number], sideLook = true): Mesh[] {
  const o = bodyRust(mp, z0, z1, top.b);
  if (!o) { console.warn("3D body: Rust gave no answer"); return []; }
  return rustBody(o, z1, top, side, bottom, offset, sideLook);
}

/** leere Netze eines Körpers (Deckel, Boden, Seiten) mit Farbe und Material */
function bodyShell(z1: number, top: { tex?: HTMLCanvasElement; mat?: Material; surface?: number }, side: RGB, bottom: RGB,
  offset: [number, number, number], sideLook: boolean): [Mesh, Mesh, Mesh] {
  // Material wie die Simulation (look.ts); tex ist nur die Gravur darüber
  const m = top.mat;
  const T: Mesh = { pos: [], nrm: [], uv: [], tex: top.tex, offset, color: m ? col(m.base, 0.9) : undefined,
    look: m ? { mat: m, kind: 0, top: top.surface ?? z1, deep: top.surface ?? z1 } : undefined };
  const B: Mesh = { pos: [], nrm: [], color: bottom, offset, look: m ? { mat: m, kind: 2 } : undefined };
  const S: Mesh = { pos: [], nrm: [], color: side, offset, look: m && sideLook ? { mat: m, kind: 1, top: top.surface ?? z1 } : undefined };
  return [T, B, S];
}

/** n Ecken mit demselben Licht (Normale) */
function flatNormals(n: number, x: number, y: number, z: number): Float32Array {
  const out = new Float32Array(n * 3);
  for (let i = 0; i < out.length; i += 3) { out[i] = x; out[i + 1] = y; out[i + 2] = z; }
  return out;
}

/** Licht der Stirnseiten: erste Hälfte nach links, zweite nach rechts */
function capNormals(pos: Float32Array): Float32Array {
  const nrm = flatNormals(pos.length / 3, 1, 0, 0);
  for (let i = 0; i < pos.length / 2; i += 3) nrm[i] = -1;
  return nrm;
}
/** Licht der vier Seiten eines Blocks: vorne, rechts, hinten, links (je 6 Ecken) */
const sideNormals = [[0, -1], [1, 0], [0, 1], [-1, 0]].flatMap(([x, y]) => Array(6).fill([x, y, 0]).flat());

/** Körper aus Rust (partsmesh.rs) als Netze: Deckel, Boden, Seiten */
function rustBody(o: RustBody, z1: number, top: { tex?: HTMLCanvasElement; mat?: Material; surface?: number }, side: RGB, bottom: RGB,
  offset: [number, number, number], sideLook = true): Mesh[] {
  const [T, B, S] = bodyShell(z1, top, side, bottom, offset, sideLook);
  const n = o.top.length / 3;
  T.pos = o.top; T.nrm = flatNormals(n, 0, 0, 1); T.uv = o.uv;
  B.pos = o.bottom; B.nrm = flatNormals(n, 0, 0, -1);
  S.pos = o.side; S.nrm = o.sideN;
  return [T, B, S];
}

export interface PartsOptions { thickness: number; sheet: boolean; lift: number }

/** Teile (und Restplatte) als 3D-Körper. Gibt auch die Anzahl Teile zurück. */
export function partsScene(shapes: any[], m: Material, o: PartsOptions): { meshes: Mesh[]; parts: number } {
  const gb = groupBounds(shapes);
  if (!gb) return { meshes: [], parts: 0 };
  const mm = (v: number) => v / MM_TO_PIXEL;
  const margin = 8;
  const b = { x0: mm(gb.minX) - margin, y0: mm(gb.minY) - margin, x1: mm(gb.maxX) + margin, y1: mm(gb.maxY) + margin };
  const tex = topTexture(shapes, m, b);
  // Fläche der Teile: alle Schnittkonturen nach Gerade/Ungerade
  const rings: Polygon[] = [];
  for (const s of shapes) if (isCut(s)) for (const p of shapeToPaths(s)) {
    if (p.closed && p.pts.length >= 3) rings.push([p.pts.map(q => [mm(q.x), mm(q.y)] as [number, number])]);
  }
  const T = Math.max(0.2, o.thickness);
  const laserBurn = isLaser() && isWoody(m);
  const edge: RGB = laserBurn ? col(m.burn, 0.85) : col(m.core ?? m.base, 0.78);
  const bottom = col(m.base, 0.8);
  // Rust (partsmesh.rs): Gerade/Ungerade, Körper und Restplatte in einem Aufruf
  const rs = partsRust(rings.map(p => p[0]), b, o.thickness, o.sheet);
  if (!rs || "error" in rs) { console.warn("3D parts: Rust gave no answer", rs && rs.error); return { meshes: [], parts: 0 }; }
  if (!rs.parts) return { meshes: rustBody(rs.bodies[0], T, { tex, mat: m }, col(m.core ?? m.base, 0.78), bottom, [0, 0, 0]), parts: 0 };
  const meshes = rustBody(rs.bodies[0], T, { tex, mat: m }, edge, bottom, [0, 0, o.sheet ? o.lift : 0], !laserBurn);
  if (rs.bodies[1]) meshes.push(...rustBody(rs.bodies[1], T, { tex, mat: m }, edge, bottom, [0, 0, 0], !laserBurn));
  return { meshes, parts: rs.parts };
}

/** Gravur abgewickelt als durchsichtiges Bild (das Material rechnet Rust): Breite = Länge entlang X, Höhe = Umfang (oben = Umfang, unten = 0) */
function wrapTexture(shapes: any[], m: Material, pxPerMm: number, along: "x" | "y" = "x"): { tex: HTMLCanvasElement; lenMm: number; yc: number } {
  const b = groupBounds(shapes);
  const margin = 15;
  // Achse entlang Y: entlang des Teils = Y der Zeichnung, rundherum = X (90° gedreht, nicht gespiegelt)
  const ay = along === "y";
  const x0 = b ? (ay ? b.minY : b.minX) / MM_TO_PIXEL - margin : 0;
  const x1 = b ? (ay ? b.maxY : b.maxX) / MM_TO_PIXEL + margin : 100;
  const lenMm = Math.max(40, x1 - x0), circ = circumference();
  const k = Math.min(pxPerMm, 4096 / Math.max(lenMm, circ));
  const tex = document.createElement("canvas");
  tex.width = Math.max(2, Math.round(lenMm * k));
  tex.height = Math.max(2, Math.round(circ * k));
  const ctx = tex.getContext("2d")!;
  const scale = k / MM_TO_PIXEL;
  const cPx = circ * MM_TO_PIXEL;
  if (ay) {
    // Bild: rechts = Y der Zeichnung, nach unten = X (intern rundherum = Umfang − X)
    ctx.save();
    ctx.transform(0, 1, 1, 0, -x0 * MM_TO_PIXEL * scale, 0);
    drawMaterialShapes(ctx, shapes, new Set(), x => x * scale, y => y * scale, scale, m);
    ctx.restore();
    return { tex, lenMm, yc: b ? circ - (b.minX + b.maxX) / 2 / MM_TO_PIXEL : circ / 2 };
  }
  drawMaterialShapes(ctx, shapes, new Set(), x => (x - x0 * MM_TO_PIXEL) * scale, y => (cPx - y) * scale, scale, m);
  const yc = b ? (b.minY + b.maxY) / 2 / MM_TO_PIXEL : circ / 2;
  return { tex, lenMm, yc };
}

/** Rundes Teil (Achse entlang x), die Mitte der Zeichnung zeigt nach vorn (zur Kamera, −y) */
export function cylinderScene(shapes: any[], m: Material, diameter: number, along: "x" | "y" = "x"): Mesh[] {
  const { tex, lenMm, yc } = wrapTexture(shapes, m, 6, along);
  const R = diameter / 2, circ = circumference();
  const rs = cylinderRust(lenMm, R, (yc / circ) * Math.PI * 2);
  if (!rs) { console.warn("3D cylinder: Rust gave no answer"); return []; }
  // Material wie die Simulation, die Zeichnung liegt als Bild darüber
  const side: Mesh = { pos: rs.pos, nrm: rs.nrm, uv: rs.uv, tex, look: { mat: m, kind: 2, uvmm: [lenMm, circ] } };
  const caps: Mesh = { pos: rs.caps, nrm: capNormals(rs.caps), color: col(m.core ?? m.base, 0.88), look: { mat: m, kind: 1 } };
  return [side, caps];
}

/**
 * Fräsergebnis (carveSim.ts) als Körper: Oberfläche mit Holzbild und Schatten nach Tiefe, Unterseite, Seiten.
 * Durchgefräste Stellen (tiefer als die Materialdicke) bleiben offen.
 */
export function carveScene(r: CarveResult, m: Material, thickness: number): Mesh[] {
  const T = Math.max(0.2, thickness);
  // alles in einem Rust-Aufruf (carvescene.rs) – Mittelwerte, Netz mit glattem Rand, Unterseite, Seiten
  const rs = carveSceneRust(r, { t: thickness });
  if (!rs) return [];   // Rust antwortet nicht: nichts zeigen
  const bottom: Mesh = { pos: rs.a, nrm: flatNormals(rs.a.length / 3, 0, 0, -1), color: col(m.base, 0.75), look: { mat: m, kind: 2 } };
  const side: Mesh = { pos: rs.b, nrm: sideNormals, color: col(m.core ?? m.base, 0.8), look: { mat: m, kind: 1, top: T } };
  return [{ pos: [], nrm: [], color: col(m.base, 0.9), data: rs.data, index: rs.index, look: { mat: m, kind: 0, top: T, deep: T } }, bottom, side];
}

/**
 * Fräsergebnis auf dem runden Teil (Drehachse): das Höhenraster aus carveSim.ts (abgewickelt, Y = mm rundherum)
 * um einen Zylinder gewickelt – Radius an jeder Stelle = Teil-Radius + Tiefe. Außerhalb des Rasters bleibt
 * die Oberfläche glatt; links und rechts ein Stück ungefrästes Material.
 */
export function cylinderCarveScene(r: CarveResult, m: Material, diameter: number): Mesh[] {
  const R = diameter / 2;
  // Tiefe der Abwicklung, Netz mit glattem Rand und Stirnseiten in einem Rust-Aufruf (carvescene.rs)
  const rs = carveSceneRust(r, { d: diameter });
  if (!rs) return [];   // Rust antwortet nicht: nichts zeigen
  const side: Mesh = { pos: [], nrm: [], data: rs.data, index: rs.index, color: col(m.base, 0.9),
    look: { mat: m, kind: 0, cyl: R, deep: R, uvmm: rs.uvmm } };
  const caps: Mesh = { pos: rs.a, nrm: capNormals(rs.a), color: col(m.core ?? m.base, 0.88), look: { mat: m, kind: 1 } };
  return [side, caps];
}

/**
 * Drehachse entlang Y: Fräsergebnis der Zeichnung in die interne Lage bringen (entlang = Y der Zeichnung,
 * rundherum = Umfang − X) – danach wie gewohnt mit cylinderCarveScene zeigen
 */
export function carveAlongY(r: CarveResult, circ: number): CarveResult {
  const h = turnGridRust(r.h, r.nx, r.ny);
  if (!h) throw new Error("grid_turn: Rust (WebAssembly) is not available");
  return { ...r, nx: r.ny, ny: r.nx, x0: r.y0, y0: circ - (r.x0 + r.nx * r.cell), h };
}
