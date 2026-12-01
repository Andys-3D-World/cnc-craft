/**
 * DREHACHSE + 3D-MODELL (STL): Rundum-Fräsen und Fräsen von mehreren Seiten – gerechnet nur in Rust (rotary3d.rs; hier
 * sofort als WebAssembly, in der App über die Brücke: rotaryRun in rotary3dRust.ts). Hier stehen die Aufrufe mit den alten Namen.
 *
 * Das Modell liegt mit seiner Längsachse auf der Drehachse (X), Mitte des Querschnitts auf y = z = 0.
 * Rohteil: runder Stab mit Radius R. Z 0 = Oberkante des Stabs (R über der Achse), Y 0 = über der Achsmitte.
 *
 * RUNDUM (4. Achse gleichzeitig): Der App-Kern (cam3d.rs → rotary_field) liefert für jeden Winkel und jede X-Stelle,
 * wie weit die Fräserspitze von der Achse weg bleiben muss. Daraus entstehen hier Bahnen auf der abgewickelten
 * Fläche: X = entlang der Achse, Y = Winkel × R (mm rundherum auf dem Rohteil), Z = Spitzenradius − R.
 * Die Umrechnung Y → A und der Vorschub passieren danach wie bei allem anderen in rotaryWrap.ts.
 *   - Schruppen: Schichten (Radius R − Zustellung …), je Schicht Zeilen entlang X im Zickzack, Fräser nie tiefer als
 *     die Schicht und nie tiefer als Modell + Aufmaß. Zeilen ganz in der Luft fallen weg.
 *   - Schlichten: Zeilen entlang der Achse (Zickzack) oder eine Spirale rundherum.
 * MEHRERE SEITEN (Indexing): Modell je Seite gedreht, dann wie normales 3D-Fräsen von oben (cam3d.rs);
 * zwischen den Seiten dreht A auf den nächsten Winkel. Ein Kern um die Achse bleibt stehen und hält das Teil.
 */
import type { Path3D } from "./cam3d";
import type { CarveResult } from "./view3d/carveSim";
import { pathsFromRaw, rotaryNow } from "./rotary3dRust.ts";
import { rustOnly } from "./wasm/rustNow.ts";

/** Spitzenradius je Winkel (Zeile j) und X-Stelle (Spalte i): h[j * nx + i] */
export interface RField { x0: number; dx: number; nx: number; nt: number; h: Float32Array }
const fieldHead = (f: RField) => ({ x0: f.x0, dx: f.dx, nx: f.nx, nt: f.nt });

/** Modell drehen: gewählte Modell-Achse → X (Länge), Querschnitt mittig auf die Achse, gleichmäßig skaliert */
export function meshForRotary(pos: Float32Array, axis: 0 | 1 | 2, length: number): { tris: Float32Array; maxR: number; scale: number } {
  const r = rotaryNow({ kind: "mesh", axis, length }, pos);
  return { tris: r.data, maxR: r.head.maxR, scale: r.head.scale };
}

/** Modell um die X-Achse drehen (Grad) */
export function rotateX(pos: Float32Array, deg: number): Float32Array {
  return rotaryNow({ kind: "rotate", degs: [deg] }, pos).data;
}

/** Punkte auf fast geraden Stücken weglassen (Abweichung höchstens tol) */
export function thin3(pts: number[][], tol: number): number[][] {
  if (pts.length < 3) return pts;
  return rustOnly<number[][]>("rotary3d_parts", { op: "thin", pts: pts.map(p => [p[0], p[1], p[2]]), tol }, "thin3", (r: unknown) => r, Array.isArray);
}

/** SCHRUPPEN rundum: Schichten, je Schicht zusammenhängende Zeilen-Gruppen im Zickzack */
export function roughRotary(f: RField, R: number, stepDown: number, core: number, tol = 0.01): Path3D[] {
  return pathsFromRaw(rotaryNow({ kind: "rough", r: R, ...fieldHead(f), stepDown, core, tol }, f.h));
}

/**
 * SCHLICHTEN rundum. dir "x": Zeilen entlang der Achse (jede Feldzeile eine Bahn-Zeile), "around": Spirale –
 * je Umdrehung um stepOver weiter in X. levels: ohne Schruppen in Zustellungen von außen nach innen.
 */
export function finishRotary(f: RField, R: number, dir: "x" | "around", stepOver: number, tol: number, levelStep = 0): Path3D[] {
  return pathsFromRaw(rotaryNow({ kind: "finish", r: R, ...fieldHead(f), dir, stepOver, tol, levelStep }, f.h));
}

/**
 * Bahnen rundherum aneinanderhängen: jede Bahn um ganze Umfänge verschieben, so dass sie dort beginnt, wo die
 * Drehachse gerade steht (sonst dreht A zwischen zwei Bahnen viele Umdrehungen zurück).
 */
export function chainRotary(paths: Path3D[], R: number): void {
  const r = pathsFromRaw(rotaryNow({ kind: "chain", r: R, paths: paths.map(p => ({ kind: p.kind, layer: p.layer, top: p.top, n: p.pts.length })) }, ...paths.map(p => p.pts)));
  r.forEach((q, k) => { paths[k].pts = q.pts; });
}

/** Vorschau: Höhenraster (abgewickelt, Zellen quadratisch) für view3d/scenes.ts → cylinderCarveScene */
export function fieldPreview(f: RField, R: number): CarveResult {
  const r = rotaryNow({ kind: "preview", r: R, ...fieldHead(f) }, f.h);
  return { nx: r.head.nx, ny: r.head.ny, x0: r.head.x0, y0: r.head.y0, cell: r.head.cell, h: r.data, minZ: r.head.minZ, moves: r.head.moves };
}
