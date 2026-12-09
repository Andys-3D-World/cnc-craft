/**
 * 3D-SZENEN für den Betrachter
 *
 *  - Teile: alles, was durchgeschnitten wird (Laser: Linien-Ebenen ab 70 % Leistung, Fräse: außen/innen,
 *    Plasma: alles Geschlossene), wird zu Körpern mit der Materialdicke. Oben die Material-Oberfläche mit der
 *    Gravur (wie die Materialansicht), Schnittkanten beim Laser auf Holz/Leder/Karton angekohlt dunkel.
 *    Auf Wunsch die Restplatte mit den Löchern dazu, die Teile herausgehoben.
 *  - Zylinder: die Zeichnung um ein rundes Teil gewickelt (Drehachse).
 */
import polygonClipping, { MultiPolygon, Polygon } from "polygon-clipping";
import earcut from "earcut";
import { Mesh } from "./viewer3d";
import { MM_TO_PIXEL, groupBounds, shapeToPaths } from "../shapeTransform";
import { Material, drawMaterialShapes, isWoody } from "../materialView";
import { isLaser, isPlasma } from "../machineMode";
import { layerForShape } from "../laserLayers";
import { circumference } from "../rotary";
import type { CarveResult } from "./carveSim";
import { carveSceneRust } from "./carveMesh.ts";
import { partsRust, type RustBody } from "./partsRust.ts";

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

/** Fläche (mehrere Polygone mit Löchern) zu einem Körper von z0 bis z1 */
export function extrude(mp: MultiPolygon, z0: number, z1: number, top: { tex?: HTMLCanvasElement; b: { x0: number; y0: number; x1: number; y1: number }; mat?: Material; surface?: number },
  side: RGB, bottom: RGB, offset: [number, number, number], sideLook = true): Mesh[] {
  const [T, B, S] = bodyShell(z1, top, side, bottom, offset, sideLook);
  const bw = top.b.x1 - top.b.x0, bh = top.b.y1 - top.b.y0;
  for (const poly of mp) {
    const flat: number[] = [], holes: number[] = [];
    poly.forEach((ring, ri) => {
      const r = ring.length > 1 && ring[0][0] === ring[ring.length - 1][0] && ring[0][1] === ring[ring.length - 1][1] ? ring.slice(0, -1) : ring;
      if (ri) holes.push(flat.length / 2);
      for (const [x, y] of r) flat.push(x, y);
      // Seitenwände
      for (let i = 0; i < r.length; i++) {
        const [ax, ay] = r[i], [bx, by] = r[(i + 1) % r.length];
        const L = Math.hypot(bx - ax, by - ay);
        if (L < 1e-9) continue;
        const nx = (by - ay) / L, ny = -(bx - ax) / L;
        S.pos.push(ax, ay, z0, bx, by, z0, bx, by, z1, ax, ay, z0, bx, by, z1, ax, ay, z1);
        for (let k = 0; k < 6; k++) S.nrm.push(nx, ny, 0);
      }
    });
    const tri = earcut(flat, holes.length ? holes : null, 2);
    for (const i of tri) {
      const x = flat[i * 2], y = flat[i * 2 + 1];
      T.pos.push(x, y, z1); T.nrm.push(0, 0, 1); T.uv!.push((x - top.b.x0) / bw, (top.b.y1 - y) / bh);
      B.pos.push(x, y, z0); B.nrm.push(0, 0, -1);
    }
  }
  return [T, B, S];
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

/** Körper aus Rust (partsmesh.rs) in die Netze wie extrude() */
function rustBody(o: RustBody, z1: number, top: { tex?: HTMLCanvasElement; mat?: Material }, side: RGB, bottom: RGB,
  offset: [number, number, number], sideLook = true): Mesh[] {
  const [T, B, S] = bodyShell(z1, top, side, bottom, offset, sideLook);
  T.pos = Array.from(o.top); T.uv = Array.from(o.uv); B.pos = Array.from(o.bottom);
  S.pos = Array.from(o.side); S.nrm = Array.from(o.sideN);
  for (let k = 0; k < o.top.length / 3; k++) { T.nrm.push(0, 0, 1); B.nrm.push(0, 0, -1); }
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
  // Rust (partsmesh.rs): Gerade/Ungerade, Körper und Restplatte in einem Aufruf; sonst wie bisher im Fenster
  const rs = partsRust(rings.map(p => p[0]), b, o.thickness, o.sheet);
  if (rs && "parts" in rs) {
    if (!rs.parts) return { meshes: rustBody(rs.bodies[0], T, { tex, mat: m }, col(m.core ?? m.base, 0.78), bottom, [0, 0, 0]), parts: 0 };
    const meshes = rustBody(rs.bodies[0], T, { tex, mat: m }, edge, bottom, [0, 0, o.sheet ? o.lift : 0], !laserBurn);
    if (rs.bodies[1]) meshes.push(...rustBody(rs.bodies[1], T, { tex, mat: m }, edge, bottom, [0, 0, 0], !laserBurn));
    return { meshes, parts: rs.parts };
  }
  const parts: MultiPolygon = rings.length ? (rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1))) : [];
  const rect: MultiPolygon = [[[[b.x0, b.y0], [b.x1, b.y0], [b.x1, b.y1], [b.x0, b.y1]]]];
  const meshes: Mesh[] = [];
  if (!parts.length) {
    // nichts wird ausgeschnitten: nur die Platte mit der Gravur
    meshes.push(...extrude(rect, 0, T, { tex, b, mat: m }, col(m.core ?? m.base, 0.78), bottom, [0, 0, 0]));
    return { meshes, parts: 0 };
  }
  // Laser auf Holz: angekohlte Schnittkante bleibt als Farbe
  meshes.push(...extrude(parts, 0, T, { tex, b, mat: m }, edge, bottom, [0, 0, o.sheet ? o.lift : 0], !laserBurn));
  if (o.sheet) {
    const rest = polygonClipping.difference(rect, parts);
    if (rest.length) meshes.push(...extrude(rest, 0, T, { tex, b, mat: m }, edge, bottom, [0, 0, 0], !laserBurn));
  }
  return { meshes, parts: parts.length };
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
  const R = diameter / 2, N = 160, circ = circumference();
  const shift = (yc / circ) * Math.PI * 2;
  // Material wie die Simulation, die Zeichnung liegt als Bild darüber
  const side: Mesh = { pos: [], nrm: [], uv: [], tex, look: { mat: m, kind: 2, uvmm: [lenMm, circ] } };
  const P = (x: number, th: number) => { const a = th - shift; return [x, -R * Math.cos(a), R * Math.sin(a)]; };
  const Nn = (th: number) => { const a = th - shift; return [0, -Math.cos(a), Math.sin(a)]; };
  for (let j = 0; j < N; j++) {
    const t0 = (j / N) * Math.PI * 2, t1 = ((j + 1) / N) * Math.PI * 2;
    // Bildzeile: oben im Bild = großes y der Zeichnung; θ wächst nach oben (vorn), y der Zeichnung auch
    const v0 = 1 - j / N, v1 = 1 - (j + 1) / N;
    const quad: [number, number, number, number][] = [[0, t0, 0, v0], [lenMm, t0, 1, v0], [lenMm, t1, 1, v1], [0, t0, 0, v0], [lenMm, t1, 1, v1], [0, t1, 0, v1]];
    for (const [x, th, u, v] of quad) { side.pos.push(...P(x, th)); side.nrm.push(...Nn(th)); side.uv!.push(u, v); }
  }
  const caps: Mesh = { pos: [], nrm: [], color: col(m.core ?? m.base, 0.88), look: { mat: m, kind: 1 } };
  for (const [x, nx] of [[0, -1], [lenMm, 1]] as const) for (let j = 0; j < N; j++) {
    const t0 = (j / N) * Math.PI * 2, t1 = ((j + 1) / N) * Math.PI * 2;
    caps.pos.push(x, 0, 0, ...P(x, t0), ...P(x, t1));
    for (let k = 0; k < 3; k++) caps.nrm.push(nx, 0, 0);
  }
  return [side, caps];
}

const MAX_QUADS = 160_000;

/**
 * Fräsergebnis (carveSim.ts) als Körper: Oberfläche mit Holzbild und Schatten nach Tiefe, Unterseite, Seiten.
 * Durchgefräste Stellen (tiefer als die Materialdicke) bleiben offen.
 */
export function carveScene(r: CarveResult, m: Material, thickness: number): Mesh[] {
  const T = Math.max(0.2, thickness);
  // alles in einem Rust-Aufruf (carvescene.rs) – Mittelwerte, Netz mit glattem Rand, Unterseite, Seiten
  const rs = carveSceneRust(r, { t: thickness });
  if (!rs) return [];   // Rust antwortet nicht: nichts zeigen
  const bottom: Mesh = { pos: Array.from(rs.a), nrm: [], color: col(m.base, 0.75), look: { mat: m, kind: 2 } };
  for (let q = 0; q < rs.a.length / 3; q++) bottom.nrm.push(0, 0, -1);
  const side: Mesh = { pos: Array.from(rs.b), nrm: [], color: col(m.core ?? m.base, 0.8), look: { mat: m, kind: 1, top: T } };
  for (const [nx2, ny2] of [[0, -1], [1, 0], [0, 1], [-1, 0]]) for (let q = 0; q < 6; q++) side.nrm.push(nx2, ny2, 0);
  return [{ pos: [], nrm: [], color: col(m.base, 0.9), data: rs.data, index: rs.index, look: { mat: m, kind: 0, top: T, deep: T } }, bottom, side];
}


/**
 * Fräsergebnis auf dem runden Teil (Drehachse): das Höhenraster aus carveSim.ts (abgewickelt, Y = mm rundherum)
 * um einen Zylinder gewickelt – Radius an jeder Stelle = Teil-Radius + Tiefe. Außerhalb des Rasters bleibt
 * die Oberfläche glatt; links und rechts ein Stück ungefrästes Material.
 */
export function cylinderCarveScene(r: CarveResult, m: Material, diameter: number): Mesh[] {
  const R = diameter / 2, circ = Math.PI * diameter, margin = 3;
  // Tiefe der Abwicklung, Netz mit glattem Rand und Stirnseiten in einem Rust-Aufruf (carvescene.rs)
  const rs = carveSceneRust(r, { d: diameter });
  if (!rs) return [];   // Rust antwortet nicht: nichts zeigen
  const lenMm = r.nx * r.cell + 2 * margin;
  const f = Math.max(1, Math.sqrt((lenMm / r.cell) * (circ / r.cell) / MAX_QUADS));
  const NT = Math.max(24, Math.ceil(circ / (r.cell * f))), ds = circ / NT, NX = Math.max(2, Math.ceil(lenMm / ds) + 1);
  const side: Mesh = { pos: [], nrm: [], data: rs.data, index: rs.index, color: col(m.base, 0.9),
    look: { mat: m, kind: 0, cyl: R, deep: R, uvmm: [NX * ds, (NT + 1) * ds] } };
  const caps: Mesh = { pos: Array.from(rs.a), nrm: [], color: col(m.core ?? m.base, 0.88), look: { mat: m, kind: 1 } };
  const half = rs.a.length / 18;
  for (let q = 0; q < rs.a.length / 3; q++) caps.nrm.push(q < half * 3 ? -1 : 1, 0, 0);
  return [side, caps];
}

/**
 * Drehachse entlang Y: Fräsergebnis der Zeichnung in die interne Lage bringen (entlang = Y der Zeichnung,
 * rundherum = Umfang − X) – danach wie gewohnt mit cylinderCarveScene zeigen
 */
export function carveAlongY(r: CarveResult, circ: number): CarveResult {
  const nx = r.ny, ny = r.nx;
  const h = new Float32Array(nx * ny);
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) h[j * nx + i] = r.h[i * r.nx + (r.nx - 1 - j)];
  return { ...r, nx, ny, x0: r.y0, y0: circ - (r.x0 + r.nx * r.cell), h };
}
