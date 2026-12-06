/**
 * DOGBONES (Bearbeiten → Dogbones)
 *
 * Ein Fräser ist rund – in einer Innenecke bleibt immer ein Rest mit seinem Radius stehen, und ein eckiger
 * Zapfen passt dann nicht in die Tasche / den Schlitz. Hier bekommt jede solche Ecke einen Kreisausschnitt mit
 * Fräser-Radius, der genau bis in die Ecke reicht:
 *  - Dogbone: Kreismittelpunkt auf der Winkelhalbierenden (Ecke liegt auf dem Kreis)
 *  - T-Bone: Kreismittelpunkt auf einer der beiden Kanten (die andere Kante bleibt voll lang)
 * Welche Ecken? Die, die aus Sicht des Materials nach innen zeigen: Fräser innen (Loch, Tasche) → die Ecken der
 * Kontur; Fräser außen (Umriss, Insel in einer Tasche) → die einspringenden Ecken.
 * Nur Ecken bis zum eingestellten Winkel und mit genug langen Kanten (Rundungen bleiben, wie sie sind).
 */
import { app } from "./editorState";
import { selectedShapes } from "./selection";
import { shapeToPaths, groupBounds } from "../shapeTransform";
import { addDogbones } from "./dogboneCore";
export * from "./dogboneCore";
import { toolForShape } from "../toolLibrary";
import { t } from "../i18n/i18n";
import { hasNull } from "../importers/importRust";
import { dialogCalc } from "../dialogCalc";
import { loadRustUi } from "../rustUi";

/** Fenster öffnen – ein Rust-Teil (src-ui/fixw.rs); hier nur die Werkzeuge des Fensters */
export function openDogboneDialog(log: (s: string) => void, done: () => void) {
  void loadRustUi().then(ui => ui!.dogbone_open({ t, log, done, app, selectedShapes, shapeToPaths, groupBounds, hasNull, dialogCalc, toolForShape, addDogbones }));
}
