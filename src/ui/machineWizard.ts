/**
 * MASCHINEN-ASSISTENT: Hersteller + Modell wählen → alles passend einstellen
 *
 *  - Maschinenart (Fräse / Laser / Plasma)
 *  - Arbeitsfläche (bed-w / bed-h), Baudrate, Nullpunkt
 *  - Laser: S-Max ($30) und M4 dynamisch
 *  - Platte (Restflächen) bekommt die neue Größe, solange darauf noch nichts markiert ist
 *  - auf Wunsch $32 (Laser-Modus) und $30 an die Maschine schreiben
 *
 * Jede Maschinenart (Fräse / Laser / Plasma) hat ihre EIGENE gewählte Maschine:
 * Im Laser-Modus zeigt der Assistent nur Laser, beim Fräsen nur Fräsen, bei Plasma nur Plasma.
 * Wechselt man oben die Art, wird automatisch die dazu gemerkte Maschine eingestellt
 * (Bettgröße, Baudrate, Nullpunkt, Steuerung) – z. B. Laser = K40, Fräse = 3018.
 *
 * Ablauf (Laden, Wechsel der Art, Zeile „Maschine: …“, Fenster, Übernehmen, $32/$30 schreiben) läuft in Rust:
 * src-ui/mwflow.rs, das Fenster zeichnet src-ui/mwz.rs. Hier bleibt die gewählte Maschine (andere Teile lesen sie sofort).
 */
import { t, T, tip, keysWithPrefix } from "../i18n/i18n";
import { brands, profiles, Origin } from "../machines/profiles";
import { setMachineMode, getMachineMode, MachineMode, MODE_CHANGED } from "../machineMode";
import { setLaserSettings, laserSettings } from "../laserLayers";
import { hasUsedArea, newPlate, getStock } from "../stock";
import { machine, sendAndWait, setRuidaOptionsProvider, syncRuidaOptions } from "../machine";
import { openUrl } from "@tauri-apps/plugin-opener";
import { selectBundledGrbl } from "./flashPage";
import { fmtLenShort, unitName } from "../units";
import { loadRustUi, rustUiNow } from "../rustUi";

/** Was gespeichert wird (Profil-Werte, ggf. von Hand angepasst) */
export interface SavedMachine {
  id: string;            // Profil-Id ("" = ohne Profil)
  name: string;          // Anzeigename zum Zeitpunkt der Auswahl
  kind: MachineMode;
  w: number; h: number; z?: number;
  baud: number;
  sMax: number;
  dynamic: boolean;
  origin: Origin;
  protocol?: "grbl" | "marlin" | "ruida" | "k40";
  board?: string; // K40-Board (M2, M3, B2 …)
  net?: string;   // Netzwerk-Adresse aus dem Profil
}

let saved: SavedMachine | null = null;
let log: (s: string) => void = () => {};
let redraw: () => void = () => {};

let hostObj: Record<string, unknown> | null = null;
/** Brücke zu Rust; erst beim ersten Gebrauch gebaut (die Tabellen kommen aus dem WebAssembly, das beim Laden der Datei noch fehlt) */
const host = () => hostObj ??= {
  t, keysWithPrefix, BRANDS: brands(), PROFILES: profiles(), getMachineMode, setMachineMode, MODE_CHANGED, setLaserSettings, laserSettings: () => laserSettings,
  hasUsedArea, newPlate, getStock, machine, sendAndWait, syncRuidaOptions, openUrl, selectBundledGrbl, fmtLenShort, unitName,
  getSaved: () => saved, setSaved: (m: SavedMachine | null) => { saved = m; }, log: (s: string) => log(s), redraw: () => redraw(),
};

export function currentMachine(): SavedMachine | null {
  return saved;
}

/** Ist die gewählte Maschine eine Ruida-Steuerung (CO₂ mit Display)? */
export function isRuidaMachine(): boolean {
  return saved?.protocol === "ruida";
}

/** K40 mit Original-Board (M2 Nano …)? */
export function isK40Machine(): boolean {
  return saved?.protocol === "k40";
}

/** Marlin-Maschine (Creality, Anycubic, MPCNC …)? */
export function isMarlinMachine(): boolean {
  return saved?.protocol === "marlin";
}

// Werte für die Ruida-Umrechnung (Bettgröße, Nullpunkt, S-Max)
setRuidaOptionsProvider(() => {
  const w = parseFloat((document.getElementById("bed-w") as HTMLInputElement | null)?.value || "") || saved?.w || 600;
  const h = parseFloat((document.getElementById("bed-h") as HTMLInputElement | null)?.value || "") || saved?.h || 400;
  const radio = document.querySelector<HTMLInputElement>('input[name="origin-select"]:checked')?.value;
  return { bedW: w, bedH: h, origin: radio || saved?.origin || "top-right", sMax: laserSettings.sMax || 1000, magic: 0x88, minPower: 0, board: saved?.board || "M2" };
});

/**
 * Direkt nach dem Aufbau der rechten Seite aufrufen (vor allem anderen, das die Bettgröße liest):
 * stellt die gespeicherte Maschine wieder ein.
 */
export function applySavedMachine() {
  rustUiNow()?.mw_restore(host());
}

export function initMachineWizard(redrawFn: () => void, logFn: (s: string) => void) {
  redraw = redrawFn;
  log = logFn;
  const now = rustUiNow();
  if (now) now.mw_init(host());
  else void loadRustUi().then(ui => ui?.mw_init(host()));
}

/** Abschnitt für die rechte Seite (Reiter Fräsen/Laser/Plasma → Arbeitsbereich und Maschine → Verbindung) */
export function machineLineHtml(): string {
  return `<div class="mw-line"><span class="mw-current"></span><button class="btn-secondary btn-compact mw-open" ${tip("mw.openTip")}>🧭 ${T("mw.open")}</button></div>`;
}

/** Erster Start ohne gewählte Maschine: Assistent einmal von selbst öffnen. Liegt schon ein Fenster offen, beim nächsten Start */
export function welcomeOnFirstStart() {
  rustUiNow()?.mw_welcome(host());
}
