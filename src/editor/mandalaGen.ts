/**
 * MANDALA-GENERATOR – Fenster (wie der Box-Generator): Werte wählen, Vorschau, „Erstellen“ setzt die Formen ein.
 * Die Geometrie entsteht in mandala.ts. Ergebnis: Außenkontur („außen“) + Muster als Löcher („innen“) oder als
 * Gravur („Mitte“), alles in einer Gruppe – zum Lasern oder Fräsen.
 *
 * Werte laden, Texte, Fenster öffnen und „Aufs Bett“ laufen in Rust (src-ui/gens1.rs), das Fenster in src-ui/mandala.rs.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { createPolyline, MM_TO_PIXEL } from "../shapeTransform";
import { t } from "../i18n/i18n";
import { MOTIFS, MANDALA_EDGES, MANDALA_CENTERS } from "../mandala";
import { loadRustUi } from "../rustUi";

function host() {
  return { loadSettings, saveSettings, t, icon, app, bedSizeMm, MM_TO_PIXEL, createPolyline, MOTIFS, MANDALA_EDGES, MANDALA_CENTERS };
}

export function openMandalaDialog(log: (s: string) => void, done: () => void) {
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => ui!.mandala_gen_open(host(), log, done)));
}
