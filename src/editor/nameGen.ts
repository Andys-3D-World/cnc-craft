/**
 * NAMEN-GENERATOR (Extras → Namen-Generator)
 *
 * Ein Name wird zu einem zusammenhängenden Schriftzug, der in einem Stück ausgeschnitten werden kann:
 *  - die Buchstaben (Schrift aus fonts.ts, Abstand auch negativ = überlappen) werden vereinigt
 *  - Verbindung: keine (Schreibschrift berührt sich selbst), Grundlinie (Steg unter den Buchstaben) oder
 *    Umriss (Versatz um alle Buchstaben, Innenräume gefüllt – die Buchstaben auf Wunsch als Gravur obendrauf)
 *  - beliebig viele Symbole (Formen-Bibliothek, src-wasm/nameicons.rs, eigenes SVG), Aufhänger als Ring oder Loch,
 *    Ritzlinien an Überlappungen, Fettung, fertige Breite
 * Fenster und Rechnung laufen in Rust (src-ui/name.rs), Werte laden, Texte, Symbole abtasten und „Aufs Bett“
 * ebenfalls (src-ui/namegl.rs). Hier bleibt nur die Brücke zu Schrift, SVG-Leser, Einstellungen und Formen.
 */
import { icon } from "../ui/icons";
import { loadSettings, matchDefaults, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { traceTextWithFont, traceGlyphsWithFont } from "./textTool";
import { rustOnly } from "../wasm/rustNow.ts";
import { parseSvg } from "../importers/svgImport";
import { createFontPicker } from "./fontPicker";
import { shapeList } from "./shapeLibrary";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";

/** Symbole für den Namen (Tabelle in Rust, src-wasm/nameicons.rs), einmal geholt */
let nameIconList: { id: string; d: string }[] | null = null;
const nameIcons = () => nameIconList ??= rustOnly<{ id: string; d: string }[]>("table", { name: "nameIcons" }, "nameIcons");

function host() {
  return {
    loadSettings, saveSettings, matchDefaults, t, keysWithPrefix, icon, traceGlyphsWithFont, traceTextWithFont, parseSvg,
    createFontPicker, app, bedSizeMm, toShapes, getLayers, newId, createPolyline, MM_TO_PIXEL, NAME_ICONS: nameIcons(), SHAPES: shapeList()
  };
}

export function openNameGenerator(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.nmg_open(host(), log, done)));
}
