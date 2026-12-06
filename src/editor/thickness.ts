/**
 * MATERIALSTÄRKE ANPASSEN (Bearbeiten → Materialstärke)
 *
 * Ein Steckmodell ist für z. B. 3 mm gezeichnet, das Holz ist aber 3,6 mm dick. Hier werden nur die Schlitze und
 * Zapfen umgerechnet, alles andere bleibt gleich groß:
 *  - Schlitz / Zapfen in einer Kante: vier Ecken in U-Form (Wand – Boden – Wand), die beiden Wände stehen
 *    senkrecht auf dem Boden und zeigen in entgegengesetzte Richtung, der Boden ist ≈ alte Stärke breit.
 *    Beide Wände rücken um die halbe Differenz auseinander (bzw. zusammen) → Mitte bleibt, wo sie war
 *  - Rechteck-Loch, dessen eine Seite ≈ alte Stärke ist: wird in dieser Richtung breiter (bzw. schmaler)
 * Schlitz oder Zapfen? Das sagt die Drehrichtung an den Ecken (zeigen sie ins Material → Schlitz).
 * Nur geschlossene Konturen; Bögen in den Schlitzen (Rundungen) werden nicht erkannt.
 * Danach auf Wunsch der Schnittspalt wie im Box-Generator: Umriss kerf/2 nach außen, Löcher kerf/2 nach innen.
 */
import { app } from "./editorState";
import { selectedShapes } from "./selection";
import { shapeToPaths, groupBounds } from "../shapeTransform";
import { adjustThickness, guessThickness } from "./thicknessCore";
export * from "./thicknessCore";
import { t } from "../i18n/i18n";
import { hasNull } from "../importers/importRust";
import { dialogCalc } from "../dialogCalc";
import { loadRustUi } from "../rustUi";

/** Fenster öffnen – ein Rust-Teil (src-ui/fixw.rs); hier nur die Werkzeuge des Fensters */
export function openThicknessDialog(log: (s: string) => void, done: () => void) {
  void loadRustUi().then(ui => ui!.thickness_open({ t, log, done, app, selectedShapes, shapeToPaths, groupBounds, hasNull, dialogCalc, adjustThickness, guessThickness }));
}
