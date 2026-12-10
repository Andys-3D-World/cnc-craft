/**
 * ZAHNRAD-GENERATOR – Fenster (Generatoren): Stirnrad, Zahnstange, Zahnriemenscheibe oder Kettenrad.
 * Stirnrad: Zähnezahl, Modul, Eingriffswinkel, Spiel, Profilverschiebung, auf Wunsch Gegenrad.
 * Zahnstange: gleiche Verzahnung, Zahl der Zähne, Rückenhöhe, auf Wunsch Ritzel. Riemenscheibe: Profil (GT2, HTD, T5),
 * Bordscheiben. Kettenrad: Kettengröße (ISO 606). Räder bekommen Bohrung (rund, Passfedernut, D-Welle) und
 * Erleichterungslöcher. Vorschau zeigt Paare im Eingriff, „Aufs Bett“ legt die Teile nebeneinander (je eine Gruppe).
 * Geometrie: gear.ts (Stirnrad, Bohrung) und src-tauri/src/geargen.rs (Zahnstange, Riemenscheibe, Kettenrad; Tabellen der Riemen und Ketten).
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens3.rs), das Fenster in src-ui/gear.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { keyFor, BORE_KINDS } from "../gear";
import { rustOnly } from "../wasm/rustNow.ts";

type Drives = { beltProfiles: string[]; belts: Record<string, unknown>; chains: { id: string; p: number; d1: number }[] };
let drivesTable: Drives | null = null;

function host() {
  // Tabellen der Riemen und Ketten kommen aus Rust (geargen.rs), einmal geholt
  const drives = drivesTable ??= rustOnly<Drives>("table", { name: "drives" }, "drives");
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, newId, toShapes, getLayers, getMachineMode, toolForShape,
    keyFor, BORE_KINDS, BELTS: drives.belts, BELT_PROFILES: drives.beltProfiles, CHAINS: drives.chains };
}

export function openGearDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.gear_gen_open(host(), log, done)));
}
