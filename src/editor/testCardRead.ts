/**
 * LASER-TESTKARTE ABLESEN – nach dem Lasern: bestes Feld anklicken, Werte als eigene Vorlage speichern,
 * Schnittbreite und Versatz hin/zurück in die Einstellungen übernehmen (mit Rückfrage).
 * Alles kommt aus den Formen der Karte, nie aus einer Tabelle. Fenster: src-ui/tcw.rs, Karte suchen und Speichern:
 * src-ui/tcreadh.rs. Hier bleibt die Brücke.
 */
import { app } from "./editorState";
import { loadRustUi, rustUiNow } from "../rustUi";
import { readGen } from "./genRun";
import { addOwnPreset } from "../ownPresets";
import { setLaserSettings } from "../laserLayers";
import { keysWithPrefix, t } from "../i18n/i18n";
import { withKerf } from "../testCard";

export const CARD_TYPE = "testCard";

function host() { return { app, readGen, addOwnPreset, setLaserSettings, keysWithPrefix, t, withKerf }; }

/** Die zuletzt erstellte Karte auf diesem Bett */
export function latestCardOnBed(): { shapes: any[]; settings: Record<string, any> } | null {
  return rustUiNow()?.tc_latest_card(host()) ?? null;
}

export function openTestCardRead(shapes: any[], settings: Record<string, any>, log: (s: string) => void) {
  void loadRustUi().then(ui => ui!.tc_read_open(host(), shapes, settings, log));
}
