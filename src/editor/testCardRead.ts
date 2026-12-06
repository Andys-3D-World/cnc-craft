/**
 * LASER-TESTKARTE ABLESEN – nach dem Lasern: bestes Feld anklicken, Werte als eigene Vorlage speichern,
 * Schnittbreite und Versatz hin/zurück in die Einstellungen übernehmen (mit Rückfrage).
 * Alles kommt aus den Formen der Karte (readCells), nie aus einer Tabelle. Rechnung: testCard.ts.
 */
import { app } from "./editorState";
import { loadRustUi } from "../rustUi";
import { readGen } from "./genRun";
import { addOwnPreset } from "../ownPresets";
import { setLaserSettings } from "../laserLayers";
import { keysWithPrefix, t } from "../i18n/i18n";
import { withKerf } from "../testCard";

export const CARD_TYPE = "testCard";

/** Die zuletzt erstellte Karte auf diesem Bett */
export function latestCardOnBed(): { shapes: any[]; settings: Record<string, any> } | null {
  const all = app().shapes;
  for (let i = all.length - 1; i >= 0; i--) {
    const g = readGen(all[i]);
    if (g?.type === CARD_TYPE) return { shapes: all.filter((s: any) => s.gen?.id === g.id), settings: g.s };
  }
  return null;
}

/** Gemessene Schnittbreite gilt auch für die Generatoren, die eine Schnittbreite fragen */
function kerfIntoGenerators(k: number) {
  const list: [string, string[]][] = [["cnc_craft_box", []], ["cnc_craft_divider", []], ["cnc_craft_birdhouse", ["nest", "ornament"]]];
  for (const [key, nested] of list) {
    try { localStorage.setItem(key, withKerf(localStorage.getItem(key), k, nested)); } catch { /* egal */ }
  }
}

export function openTestCardRead(shapes: any[], settings: Record<string, any>, log: (s: string) => void) {
  // ganzes Fenster aus Rust (src-ui/tcw.rs), Felder, Vorlage und Versatz-Text rechnet src-wasm/tcread.rs.
  // Hier bleibt nur Speichern und Protokoll
  void loadRustUi().then(ui => {
    document.getElementById("tc-read-overlay")?.remove();
    const texts = Object.fromEntries(keysWithPrefix("tcard.").map(k => [k, t(k)]));
    ui!.open_test_card_read(JSON.stringify(texts), shapes, settings.material, settings.thickness, {
      save: (name: string, preset: Record<string, unknown>) => { addOwnPreset("laser", name, preset); log(t("tcard.saved", { name })); },
      kerf: (k: number) => { setLaserSettings({ kerf: k }); kerfIntoGenerators(k); log(t("tcard.kerfSaved", { k })); },
      scan: (points: { speed: number; mm: number }[], list: string) => { setLaserSettings({ scanOffsets: points }); log(t("tcard.scanSaved", { list })); },
    });
  });
}
