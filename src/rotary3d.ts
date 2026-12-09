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
import { rotaryNow } from "./rotary3dRust.ts";

/** Spitzenradius je Winkel (Zeile j) und X-Stelle (Spalte i): h[j * nx + i] */
export interface RField { x0: number; dx: number; nx: number; nt: number; h: Float32Array }

/** Modell drehen: gewählte Modell-Achse → X (Länge), Querschnitt mittig auf die Achse, gleichmäßig skaliert */
export function meshForRotary(pos: Float32Array, axis: 0 | 1 | 2, length: number): { tris: Float32Array; maxR: number; scale: number } {
  const r = rotaryNow({ kind: "mesh", axis, length }, pos);
  return { tris: r.data, maxR: r.head.maxR, scale: r.head.scale };
}
