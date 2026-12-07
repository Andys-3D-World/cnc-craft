/**
 * MATERIAL-DATENBANK (Seite „Werkzeuge“ → Werkzeug-Einstellungen → 📚)
 *
 * Tabelle aller Materialien für den Schnittdaten-Rechner: Schnittgeschwindigkeit vc, Zahnvorschub (Faktor × Ø,
 * höchstens fz max) und Zustellung (Faktor × Ø), dazu „Meine Fräs-Profile“. Fenster: src-ui/matdb.rs, Zeilen und
 * Änderungen: src-ui/matdbh.rs. Daten und Regeln bleiben in toolLibrary.ts und millProfiles.ts.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { MATERIALS, materialName, materialEdited, setMaterial, resetMaterial, addMaterial, removeMaterial, calcCutData,
  typeGeom, toolSettings, getTools, getTool, activeTool, toolLabel, toolForShape } from "../toolLibrary";
import { getMillProfiles, addMillProfile, updateMillProfile, removeMillProfile } from "../millProfiles";
import { fmtFeed, fmtLenShort, isInch, unitName } from "../units";

function host() {
  return {
    t, keysWithPrefix, MATERIALS, toolSettings, materialName, materialEdited, setMaterial, resetMaterial, addMaterial, removeMaterial,
    calcCutData, typeGeom, getTools, getTool, activeTool: () => activeTool, toolLabel, toolForShape,
    getMillProfiles, addMillProfile, updateMillProfile, removeMillProfile, fmtFeed, fmtLenShort, isInch, unitName,
  };
}

export function openMaterialDb() {
  void loadRustUi().then(ui => ui?.matdb_open(host()));
}
