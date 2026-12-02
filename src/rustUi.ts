/**
 * OBERFLÄCHE IN RUST LADEN (src-ui, Weg A): einmal laden, danach für alle Teile dasselbe Modul – die 2D-Ansicht
 * (view2dRust.ts) und die Fenster in Rust (z. B. der Mandala-Generator). null = nicht da (dann bleibt alles wie bisher).
 */
let mod: Promise<any | null> | null = null;

export function loadRustUi(): Promise<any | null> {
  if (!mod) mod = (async () => {
    try {
      // erzeugt von npm run build:ui (scripts/buildUi.mjs)
      const ui = await import("./uiGen/cnc_ui.js");
      ui.initSync({ module: await (await fetch(new URL("./uiGen/cnc_ui_bg.wasm", import.meta.url))).arrayBuffer() });
      return ui;
    } catch (e) {
      console.warn("Rust UI not available:", e);
      return null;
    }
  })();
  return mod;
}
