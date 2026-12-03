/**
 * OBERFLÄCHE IN RUST LADEN (src-ui, Weg A): einmal laden, danach für alle Teile dasselbe Modul – die 2D-Ansicht
 * (view2dRust.ts) und die Fenster in Rust (z. B. der Mandala-Generator). null = nicht da (dann bleibt alles wie bisher).
 */
import { t } from "./i18n/i18n";

let mod: Promise<any | null> | null = null;

export function loadRustUi(): Promise<any | null> {
  if (!mod) mod = (async () => {
    try {
      // erzeugt von npm run build:ui (scripts/buildUi.mjs)
      const ui = await import("./uiGen/cnc_ui.js");
      ui.initSync({ module: await (await fetch(new URL("./uiGen/cnc_ui_bg.wasm", import.meta.url))).arrayBuffer() });
      // Texte mit Zahlen setzt t() ein – bei Zoll stellt es „{w} mm“ um wie in den bisherigen Fenstern
      ui.set_text_format?.((key: string, vars: string) => t(key, JSON.parse(vars)));
      return ui;
    } catch (e) {
      console.warn("Rust UI not available:", e);
      return null;
    }
  })();
  return mod;
}
