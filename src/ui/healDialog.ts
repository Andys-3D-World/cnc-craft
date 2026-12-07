/**
 * VEKTOREN SCHLIESSEN: offene Pfade der Auswahl (oder des ganzen Projekts) zu geschlossenen verbinden.
 * Der Ablauf ist in Rust (src-ui/healh.rs), das Fenster in src-ui/heal.rs, gerechnet wird in pathops.rs (op "joinChains").
 * Hier bleibt nur die Brücke zu Zeichnung, Übersetzung und Rechnung.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { state } from "../main";
import { pts as rustPts } from "../editor/pathOpsRust";
import { replaceWithJoined } from "../offsetModes";
import { isClosedShape, shapeToPaths, MM_TO_PIXEL } from "../shapeTransform";
import { fmtLenU } from "../units";
import { rustOnly } from "../wasm/rustNow";

function host() {
  return { app: () => state, t, keysWithPrefix, rustPts, replaceWithJoined, isClosedShape, shapeToPaths, MM: MM_TO_PIXEL, fmtLenU, rustOnly };
}

export function openHealDialog(log: (s: string) => void, onChange: () => void) {
  void loadRustUi().then(ui => ui?.heal_open(host(), log, onChange));
}
