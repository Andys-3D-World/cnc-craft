/**
 * GEBURTSBUCHSTABE – Fenster (Generatoren): Buchstabe + Schrift + Höhe, Name, Geburtsdatum, Uhrzeit/Größe/Gewicht,
 * bis zu 3 eigene Bilder (PNG, JPG, SVG …) und kleine Motive. Die Aufteilung macht birthLetter.ts; hier werden die
 * Texte nachgezeichnet, die Vorschau gezeigt und alles als eine Gruppe aufs Bett gelegt:
 *   Umriss → stärkste Linien-Ebene (schneiden)   Name → Füll-Ebene (gravieren, an der Fräse Tasche)
 *   Datum, Daten, Symbole, Motive → schwächste Linien-Ebene (Einzellinien)   Bilder → Füll-Ebene (Bild gravieren)
 * Fremder Text (Name, Daten, Dateinamen) kommt nie ins innerHTML – nur als Geometrie bzw. textContent.
 *
 * Werte laden, Texte, Fenster öffnen, Bilder laden, Schrift nachzeichnen und „Aufs Bett“ laufen in Rust (src-ui/gens5.rs), das Fenster in src-ui/birth.rs.
 */
import { icon } from "../ui/icons";
import { editImages, loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { traceTextWithFont } from "./textTool";
import { traceSingleLine } from "./singleLine";
import { createFontPicker } from "./fontPicker";
import { createImageShape } from "../raster/imageShape";
import { getLayers } from "../laserLayers";
import { t, currentLanguage, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { MOTIF_KINDS } from "../birthLetter";

function host() {
  return { loadSettings, saveSettings, editImages, t, currentLanguage, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, toShapes,
    traceTextWithFont, traceSingleLine, createFontPicker, createImageShape, getLayers, MOTIF_KINDS };
}

export function openBirthLetterDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.birth_letter_gen_open(host(), log, done)));
}
