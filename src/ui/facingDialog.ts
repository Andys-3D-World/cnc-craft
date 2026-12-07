/**
 * ASSISTENT „Rohteil beidseitig planen“ (gegen Verzug durch innere Spannungen) / „Opferplatte planen“
 *
 * Aus dem 3D-Fräsen aufrufbar. Fläche, Tiefe je Seite und Werkzeug wählen, „Als Auftrag laden“ – dann Seite 1 fräsen,
 * Platte wenden, Z neu nullen, denselben Auftrag noch einmal fräsen. Ablauf: src-ui/facingh.rs, Fenster: src-ui/facew.rs,
 * Bahn und G-Code: src-wasm/facing.rs. Hier bleibt nur die Brücke.
 */
import { isLathe } from "../machineMode";
import { t, ascii, tMm } from "../i18n/i18n";
import { getTools, DEFAULT_PLUNGE, cutDiameter } from "../toolLibrary";
import { spindleCode } from "../spindleDir";
import { loadGcodeFromText } from "../machineStream";
import { facingPath, facingJsonOk } from "../facing";
import { rustNow } from "../wasm/rustNow";
import { loadRustUi } from "../rustUi";

export interface FacingStart {
  x0: number; y0: number; w: number; h: number;
  thick: number;      // Materialdicke vorher (mm), 0 = unbekannt
  height: number;     // Höhe des Modells (mm), 0 = unbekannt
  spoil?: boolean;    // Opferplatte planen (eine Seite, ganzes Bett) statt Rohteil beidseitig
  bed?: { w: number; h: number }; // Bettgröße: Fräsermitte bleibt darin (Nullpunkt links unten)
}

function host() {
  return { isLathe, t, ascii, tMm, getTools, DEFAULT_PLUNGE, cutDiameter, spindleCode, loadGcodeFromText, facingPath, facingJsonOk, rustNow };
}

/**
 * @param start   Fläche und Dicke (aus dem 3D-Fräsen)
 * @param onDone  nach „Als Auftrag laden“: Abtrag je Seite (z. B. um die Materialdicke anzupassen)
 */
export async function openFacingDialog(start: FacingStart, log: (s: string) => void, onDone?: (depth: number) => void) {
  (await loadRustUi())?.face_open(host(), start, log, onDone);
}
