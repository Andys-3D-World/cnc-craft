/**
 * grblHAL BESCHREIBT SEINE EINSTELLUNGEN SELBST
 *
 * grblHAL kennt viel mehr $-Einstellungen als GRBL 1.1 – und welche es gibt, hängt davon ab, wie die
 * Firmware gebaut wurde (Web Builder: Doppelmotoren, WLAN, SD-Karte …). Statt alles fest einzubauen,
 * fragt die $$-Seite das Board:
 *   $EG  -> [SETTINGGROUP:id|eltern|Name]
 *   $ES  -> [SETTING:id|gruppe|Name|Einheit|Datentyp|Format|Min|Max|Neustart|leer erlaubt]
 *   $ESG -> "id","Name","Einheit","Beschreibung",       (Beschreibung englisch, \n = neue Zeile)
 * Datentyp: 0 Ja/Nein, 1 Bitfeld, 2 Bitfeld mit „ein“-Bit, 3 Auswahl, 4 Achsen-Maske, 5 Ganzzahl,
 *           6 Kommazahl, 7 Text, 8 Passwort, 9 IPv4-Adresse. Bei 1–3 stehen die Auswahl-Texte in Format.
 * Quelle: grblHAL core report.c (SettingsFormat_MachineReadable / SettingsFormat_Grbl), settings.h.
 *
 * Alle Texte kommen vom Board – in der Oberfläche immer mit esc() einsetzen.
 *
 * Gelesen wird nur in Rust (src-tauri/src/halinfo.rs, im Fenster als WebAssembly: Befehle hal_line, hal_flush, hal_reset,
 * hal_swap, hal_state in src-wasm/lib.rs). Rust behält den Stand, auch je Maschine; `hal` hier ist nur die Ansicht darauf
 * (wird beim Lesen von settings/groups aus Rust geholt, wenn sich etwas geändert hat).
 */
import { rustNow } from "./wasm/rustNow.ts";

export interface HalSetting {
  id: number;
  group: number;
  name: string;
  unit: string;
  type: number;
  labels: string[];   // Bitfeld/Auswahl: Text je Bit bzw. je Wert
  min: string;
  max: string;
  reboot: boolean;    // Änderung wirkt erst nach Neustart des Boards
  desc: string;
}

const settings = new Map<number, HalSetting>();
const groups = new Map<number, string>();
let dirty = true;

/** Stand aus Rust holen (nur wenn sich seit dem letzten Mal etwas geändert hat) */
function sync() {
  if (!dirty) return;
  dirty = false;
  const r = rustNow<{ settings: HalSetting[]; groups: [number, string][] }>("hal_state", {});
  settings.clear();
  groups.clear();
  for (const s of r?.settings ?? []) settings.set(s.id, s);
  for (const [k, v] of r?.groups ?? []) groups.set(k, v);
}

export const hal = {
  loaded: false,
  get settings(): Map<number, HalSetting> { sync(); return settings; },
  get groups(): Map<number, string> { sync(); return groups; },
};

/** Offene mehrzeilige Beschreibung abschließen (nach $ESG oder wenn etwas anderes kommt) */
export function flushHal() {
  rustNow("hal_flush", {});
  dirty = true;
}

/** Beim Umschalten (mehrere Maschinen, Kennung "m1", "m2" …): Infos der alten Maschine wegpacken, die der neuen zurückholen */
export function swapHal(from: string | undefined, to: string) {
  const r = rustNow<{ loaded: boolean }>("hal_swap", { from: from ?? null, to, loaded: hal.loaded });
  hal.loaded = !!r?.loaded;
  dirty = true;
}

export function resetHal() {
  rustNow("hal_reset", {});
  hal.loaded = false;
  dirty = true;
}

/**
 * Antwortzeile von $EG / $ES / $ESG einlesen. true = war eine solche Zeile (nicht in der Konsole zeigen)
 */
export function parseHalLine(raw: string): boolean {
  const r = rustNow<boolean>("hal_line", { raw });
  dirty = true;
  return r === true;
}
