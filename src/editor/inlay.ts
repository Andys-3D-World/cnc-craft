/**
 * INLAY (Fräse, V-Stichel): aus der Auswahl Tasche + Stecker machen
 *
 *  - Original  → V-Carve-Tasche mit flachem Boden in Tiefe P
 *  - Kopie     → gespiegelt rechts daneben, „Stecker“: außen herum V-gecarvt, Start-Tiefe S = P − Leimspalt,
 *                Wände bis S + P. Umgedreht in die Tasche leimen, Rest des Stecker-Bretts abschneiden/abhobeln.
 * Bahnen und G-Code: nur Rust (vcarve.rs, millgcode.rs – Arten "vcarve" und "vplug").
 */
import { t } from "../i18n/i18n";
import { isClosedShape, cloneShape, newId } from "../shapeTransform";
import { ruleNow } from "../ruleCheckRust";
import { loadRustUi } from "../rustUi";

/**
 * Tasche + Stecker aus den gewählten Formen – nur Rust (src-tauri/src/rules.rs, inlayParts): die Originale werden zur
 * V-Carve-Tasche, dazu die Stecker (gespiegelt rechts daneben). null = keine Größe oder keine Antwort (dann passiert nichts)
 */
const inlayRust = (call: unknown[]) => ruleNow<{ plugs: any[]; sel: any[] } | null>(call, null,
  r => r === null || (!!r && Array.isArray(r.plugs) && Array.isArray(r.sel)));

/** Fenster öffnen – ein Rust-Teil (src-ui/fixw.rs); hier nur die Werkzeuge des Fensters */
export function openInlayDialog(state: any, redraw: () => void, log: (s: string) => void) {
  void loadRustUi().then(ui => ui!.inlay_open({ t, log, redraw, state, isClosedShape, cloneShape, newId, inlayRust }));
}
