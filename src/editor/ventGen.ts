/**
 * LÜFTUNGSGITTER / LOCHMUSTER – Fenster (Generatoren): Form, Muster, Lochgröße, Steg, Rand, Platte und
 * Befestigungslöcher. „Aufs Bett“ legt Löcher und Umriss als eine Gruppe in die Bettmitte (stärkste Linien-Ebene).
 * Geometrie: vent.ts.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens1.rs), das Fenster in src-ui/vent.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t } from "../i18n/i18n";
import { VENT_SHAPES, VENT_PATTERNS } from "../vent";
import { loadRustUi } from "../rustUi";
import { save, open } from "@tauri-apps/plugin-dialog";
import { writeFile, readTextFile } from "@tauri-apps/plugin-fs";

function host() {
  return { loadSettings, saveSettings, t, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, getLayers, getMachineMode, toolForShape, VENT_SHAPES, VENT_PATTERNS };
}

export function openVentDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.vent_gen_open(host(), log, done)));
}

/** Teile und eigene Generatoren (src-ui/ownw.rs) – hier nur die Datei-Fenster */
export function openOwnDialog(log: (s: string) => void, done: () => void) {
  const filters = [{ name: "CNC Craft", extensions: ["ccpart", "txt"] }];
  const savePart = async (name: string, text: string) => {
    const path = await save({ defaultPath: `${name.replace(/[^\p{L}\p{N} _-]/gu, "").trim() || "part"}.ccpart`, filters });
    if (path) await writeFile(path, new TextEncoder().encode(text));
    return path;
  };
  const openPart = async () => {
    const path = await open({ multiple: false, filters });
    if (typeof path !== "string") return null;
    return { name: path.replace(/^.*[\\/]/, "").replace(/\.[^.]*$/, ""), text: await readTextFile(path) };
  };
  const inEdit = editContext();
  void loadRustUi().then(ui => inEdit(() => ui!.own_gen_open({ ...host(), savePart, openPart }, log, done)));
}
