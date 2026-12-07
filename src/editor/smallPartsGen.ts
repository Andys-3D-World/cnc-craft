/**
 * ETIKETT, SCHLÜSSELANHÄNGER, FOTORAHMEN: ein gemeinsames Fenster, die Felder kommen je Teil aus einer Liste.
 * Geometrie: nur Rust (smallparts.rs). Text wird wie bei den anderen Generatoren nachgezeichnet und graviert.
 *
 * Werte laden, Texte, Fenster öffnen, Schrift nachzeichnen und „Aufs Bett“ laufen in Rust (src-ui/gens4.rs), das Fenster in src-ui/sp.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { traceTextWithFont } from "./textTool";
import { createFontPicker } from "./fontPicker";
import { rowLayout } from "../smallParts";

function host() {
  return { loadSettings, saveSettings, t, keysWithPrefix, icon, app, bedSizeMm, MM_TO_PIXEL, newId, createPolyline, toShapes, getLayers, traceTextWithFont, createFontPicker, rowLayout };
}

type Kind = "label" | "keychain" | "frame";

function openPart(kind: Kind, log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.small_part_gen_open(kind, host(), log, done)));
}

export const openLabelDialog = (log: (s: string) => void, done: () => void) => openPart("label", log, done);
export const openKeychainDialog = (log: (s: string) => void, done: () => void) => openPart("keychain", log, done);
export const openFrameDialog = (log: (s: string) => void, done: () => void) => openPart("frame", log, done);
