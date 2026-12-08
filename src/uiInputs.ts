/**
 * EIGENSCHAFTEN-FELDER (rechte Seite): Position, Größe, Drehung, Frästiefe, Haltestege, An-/Wegfahren, Trochoidal,
 * Flöte und Zwiebelhaut der Auswahl – nur noch die Hülle. Der Ablauf ist in Rust (src-ui/propin.rs); hier bleiben die
 * Funktionen und Grenzwerte aus TypeScript, die er braucht (Formen verschieben/drehen/skalieren und die Regeln je Form).
 */
import { FLUTE_DEFAULT, fluteFits, fluteSettings } from "./fluting";
import { TRO_DEFAULT, TRO_STEP_MAX, TRO_STEP_MIN, TRO_W_MAX, TRO_W_MIN, troFits, troSettings } from "./trochoid";
import { MM_TO_PIXEL, groupBounds, translateShape, scaleShape, rotateShape } from "./shapeTransform";
import { cleanMillDir } from "./millDir";
import { leadOptions, LEAD_MIN, LEAD_MAX, LEAD_DEFAULT_LEN } from "./millLead";
import { autoFractions } from "./tabs";
import { skinFacts, SKIN_DEFAULT, SKIN_MIN, SKIN_MAX, SKIN_FEED_MIN } from "./onionSkin";
import { rustUiNow } from "./rustUi";

export function setupUiInputs(redraw: () => void) {
  rustUiNow()?.prop_inputs_setup({
    FLUTE_DEFAULT, fluteFits, fluteSettings, TRO_DEFAULT, TRO_STEP_MAX, TRO_STEP_MIN, TRO_W_MAX, TRO_W_MIN, troFits, troSettings,
    MM_TO_PIXEL, groupBounds, translateShape, scaleShape, rotateShape, cleanMillDir, leadOptions, LEAD_MIN, LEAD_MAX, LEAD_DEFAULT_LEN,
    autoFractions, skinFacts, SKIN_DEFAULT, SKIN_MIN, SKIN_MAX, SKIN_FEED_MIN,
  }, redraw);
}

/**
 * Trägt die echten Millimeter-Maße der aktuellen Auswahl in die Felder ein.
 * (Der Parameter ist nur noch aus Kompatibilitätsgründen da.)
 */
export function updateDimensionInputs(_shape: any) {
  rustUiNow()?.prop_inputs_update();
}
