/**
 * BEFEHLSSUCHE (Strg+K / Cmd+K): Namen tippen, Enter drücken.
 * Das Fenster samt Suche ist ein Rust-Teil (src-ui/cmdkw.rs); hier nur die Taste und der Knopf.
 */
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";

export function openCommandPalette() {
  // das Fenster ist ein Rust-Teil (src-ui/cmdkw.rs)
  void loadRustUi().then(ui => ui!.cmdk_open({ t }));
}

export function initCommandPalette() {
  document.addEventListener("keydown", e => {
    if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "k") {
      e.preventDefault();
      if (document.querySelector(".dlg-overlay")) return; // ein Fenster ist offen
      openCommandPalette();
    }
  }, true);
  document.getElementById("btn-cmd-search")?.addEventListener("click", openCommandPalette);
}
