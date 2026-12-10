/**
 * SCHRIFTEN: der eigene Text in jeder Schrift, mit Filtern, Favoriten, eigenen Dateien und der Prüfung „Passt der Fräser?“.
 * Ein Klick nimmt die Schrift für den nächsten Text. Alles ohne Internet.
 * Ablauf: src-ui/fonth.rs, Fenster: src-ui/font.rs (Schriftnamen nur als Text). Schriften laden, messen und Dateien kommen über diesen host.
 */
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { icon } from "./icons";
import { t, keysWithPrefix } from "../i18n/i18n";
import { addFontFiles, bundledFonts, customFontNames, fontFavs, loadUserFont, previewFamily, removeUserFont, resolveFont, SINGLE_LINE_FONT, systemFonts, toggleFontFav, userFontList, userFontsReady } from "../editor/fonts";
import { largestTool, minHeight } from "../editor/fontFit";
import { setNextTextFont } from "../editor/textTool";
import { getTools } from "../toolLibrary";
import { loadRustUi } from "../rustUi";

export function openFontTester(log: (s: string) => void) {
  const host = {
    t, keysWithPrefix, icon, open, readFile, getTools, addFontFiles, BUNDLED: bundledFonts(), customFontNames, fontFavs, loadUserFont, previewFamily, removeUserFont,
    resolveFont, SINGLE_LINE_FONT, systemFonts: () => systemFonts(), toggleFontFav, userFontList, userFontsReady, largestTool: (m: Uint8Array, w: number, h: number) => largestTool(m, w, h),
    minHeight, setNextTextFont,
  };
  void loadRustUi().then(ui => ui!.font_tester_open(host, log));
}
