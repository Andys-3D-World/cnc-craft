/**
 * OBERFLÄCHE IN RUST LADEN (src-ui, Weg A): einmal laden, danach für alle Teile dasselbe Modul – die 2D-Ansicht
 * (view2dRust.ts) und alle Fenster und Bedienfelder. main.ts wartet beim Start darauf, bevor die Oberfläche gebaut wird;
 * null = nicht da (dann zeigt main.ts eine rote Meldung – eine alte Fassung der Fenster gibt es nicht mehr).
 */
import { t } from "./i18n/i18n";
import { setUiTools } from "./toolRust.ts";

let mod: Promise<any | null> | null = null;
let ready: any | null = null;

/** schon geladenes Modul – nach dem Start (main.ts wartet darauf) immer da, außer das Laden ist gescheitert */
export function rustUiNow(): any | null { return ready; }

export function loadRustUi(): Promise<any | null> {
  if (!mod) mod = (async () => {
    try {
      // erzeugt von npm run build:ui (scripts/buildUi.mjs)
      const ui = await import("./uiGen/cnc_ui.js");
      // asynchron übersetzen: Chromium (WebView2 unter Windows, Vorschau) erlaubt das Übersetzen auf einmal (initSync)
      // nur bis 8 MB – das Modul ist größer, sonst bliebe unter Windows alles beim bisherigen Zeichnen
      await ui.default({ module_or_path: await (await fetch(new URL("./uiGen/cnc_ui_bg.wasm", import.meta.url))).arrayBuffer() });
      // Texte mit Zahlen setzt t() ein – bei Zoll stellt es „{w} mm“ um wie in den bisherigen Fenstern
      ui.set_text_format?.((key: string, vars: string) => t(key, JSON.parse(vars)));
      ready = ui;
      setUiTools(ui);   // Fräser-Bilder ab jetzt sofort aus Rust (toolRust.ts)
      return ui;
    } catch (e) {
      console.warn("Rust UI not available:", e);
      return null;
    }
  })();
  return mod;
}
