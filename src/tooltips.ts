/**
 * HINWEIS-TEXTE (Tooltips) für alle Elemente mit data-tip="..." – nur noch die Hülle; alles Weitere in Rust
 * (src-ui/tips.rs): erscheinen nach kurzer Verzögerung am Element, bleiben im Fenster, Tastenkürzel „(Strg+Z)“ hervorgehoben.
 */
import { rustUiNow } from "./rustUi";

export function initLightBurnTooltips() {
  rustUiNow()?.tooltips_init();
}
