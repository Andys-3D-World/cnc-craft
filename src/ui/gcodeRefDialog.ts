/**
 * G-CODE NACHSCHLAGEN: Fenster mit allen Befehlen, Suche und Angabe, ob GRBL sie kennt.
 * Daten: gcodeRef.ts, Texte: „gref.…“ in den Sprachdateien.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { gcodeRefList, type RefEntry } from "../gcodeRef";
import { loadRustUi } from "../rustUi";

/** Erklärung in einer Zeile (Hinweis an der G-Code-Liste) */
export function refTip(r: RefEntry): string {
  return `${r.code} – ${t("gref." + r.id)}${r.support === "yes" ? "" : " · " + t("gref.support." + r.support)}`;
}

export function openGcodeRef(start = "") {
  // das Fenster in Rust (src-ui/gref.rs)
  void loadRustUi().then(ui => {
    document.getElementById("gref-overlay")?.remove();
    const texts = Object.fromEntries([...keysWithPrefix("gref."), "dlg.close"].map(k => [k, t(k)]));
    ui!.open_gcode_ref(JSON.stringify(texts), JSON.stringify(gcodeRefList()), start);
  });
}
