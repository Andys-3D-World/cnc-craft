/**
 * SCHRIFTAUSWAHL im Text-Dialog
 *
 * Knopf mit dem Namen der Schrift (in der Schrift selbst geschrieben). Klick öffnet eine Liste
 * mit Suchfeld und den Gruppen „Mitgeliefert“, „Eigene Dateien“ und „System“.
 * Schriftnamen kommen aus dem System bzw. aus Dateinamen -> nur über textContent einsetzen.
 * Die Auswahl selbst baut Rust (src-ui/fontpick.rs).
 */
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { t, keysWithPrefix } from "../i18n/i18n";
import { rustUiNow } from "../rustUi";
import { bundledFonts, addFontFiles, customFontNames, fontFavs, loadUserFont, previewFamily, systemFonts, userFontList } from "./fonts";

export interface FontPicker {
  get(): string;
  setMissing(missing: boolean): void;
}

type Source = "bundled" | "system" | "custom";

export function createFontPicker(host: HTMLElement, initial: string, onChange: (family: string) => void): FontPicker {
  // die Auswahl baut src-ui/fontpick.rs; hier bleibt, was im Browser bzw. in Tauri liegt
  const texts = Object.fromEntries([...keysWithPrefix("text.font"), ...keysWithPrefix("text.cat."), "ft.favs"].map(k => [k, t(k)]));
  return rustUiNow()!.font_picker(host, JSON.stringify({ initial, bundled: bundledFonts().map(b => ({ family: b.family, cat: b.cat })) }), JSON.stringify(texts), {
    custom: () => customFontNames(),
    favs: () => fontFavs(),
    preview: (f: string, s: Source) => previewFamily(f, s),
    loadUser: (f: string) => { const uf = userFontList().find(x => x.name === f); return uf ? loadUserFont(uf) : null; },
    system: (refresh: boolean) => systemFonts(refresh).then(m => [...m.keys()]),
    choose: () => open({
      multiple: true, directory: false, title: t("text.fontLoadFile"),
      filters: [{ name: t("text.fontFileFilter"), extensions: ["ttf", "otf", "woff", "woff2", "zip"] }]
    }),
    add: async (sel: string | string[]) => {
      const files: { name: string; data: Uint8Array }[] = [];
      for (const path of Array.isArray(sel) ? sel : [sel]) files.push({ name: String(path), data: await readFile(String(path)) });
      return (await addFontFiles(files)).names;
    },
    change: onChange,
  }) as FontPicker;
}
