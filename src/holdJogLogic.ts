/**
 * GEDRÜCKT HALTEN ZUM FAHREN – Werte, Typen und Startwerte. Die Entscheidungen rechnet nur Rust
 * (src-tauri/src/jogrules.rs, gerufen über jogRulesRust.ts).
 *
 * Solange ein Pfeil gedrückt ist, fährt die Maschine; beim Loslassen hält sie sofort an.
 * Wie beim Gamepad (gamepadLogic.ts): GRBL kennt kein „fahre, bis ich Stopp sage“. Darum gehen kurze
 * `$J=`-Schritte hinaus, immer nur so viele, wie die Maschine in einem Bruchteil einer Sekunde abfährt.
 * Loslassen schickt Jog-Abbruch (0x85): GRBL leert sofort alle Jog-Fahrten, ohne Reset – die Position bleibt gültig.
 * Reißt die Verbindung ab oder hängt das Fenster, kommen keine neuen Schritte: Die Maschine bleibt nach den
 * wenigen Schritten in der Warteschlange von selbst stehen.
 *
 * Nur GRBL-Familie (GRBL, grblHAL, FluidNC, Grbl_ESP32, MKS …). Marlin bestätigt Zeilen schon beim Einplanen
 * (bis zu 16 Fahrten liefen nach), Ruida und K40 kennen gar keinen Jog-Abbruch: dort gibt es diesen Modus nicht,
 * und es geht auch kein GRBL-Byte hinaus.
 *
 * Grenzen: wie die Pfeil-Knöpfe nur im Bett (jogLimit.ts) und – wenn die Maschine referenziert ist und $130–$132
 * kennt – nie über den Verfahrweg hinaus (softLimits.ts). Z wird so auch oben begrenzt.
 */
export { STEP_S, MAX_INFLIGHT } from "./gamepadLogic.ts";

/** Wie oft nachgeschoben und geprüft wird */
export const TICK_MS = 50;
/** Abstand zum Ende des Verfahrwegs: GRBL lehnt Ziele genau auf der Grenze je nach Rundung ab */
export const TRAVEL_MARGIN = 0.2;
/** Z ohne bekanntes $112: nicht schneller als das (sonst plant der Schritt mehr Weg, als Z in der Zeit schafft) */
export const Z_FALLBACK_MAX = 600;

// ---------------- Geschwindigkeitsstufen ----------------

export const LEVELS = ["slow", "medium", "fast"] as const;
export type SpeedLevel = typeof LEVELS[number];

export const FEED_MIN = 50, FEED_MAX = 5000;

export interface JogPrefs {
  hold: boolean;                        // Pfeile fahren, solange sie gedrückt sind (sonst: ein Schritt je Klick)
  level: SpeedLevel;
  feeds: Record<SpeedLevel, number>;    // mm/min je Stufe
}

/** Startwert, bis Rust die gespeicherten Einstellungen geprüft hat */
export function defaultPrefs(): JogPrefs {
  return { hold: false, level: "medium", feeds: { slow: 200, medium: 1000, fast: 3000 } };
}

// ---------------- Darf gerade gefahren werden? ----------------

export interface HoldContext {
  connected: boolean;
  protocol: string;
  firmware: string;
  state: string;       // Idle, Run, Hold, Jog, Alarm …
  jobActive: boolean;  // auch pausiert: dann nicht fahren
  busy: boolean;       // Werkzeugwechsel, Antasten, Makro
  dialog: boolean;     // ein Fenster ist offen
  focused: boolean;    // CNC Craft ist das aktive, sichtbare Fenster
}

export type HoldBlock = "notConnected" | "protocol" | "alarm" | "job" | "busy" | "dialog" | "focus" | "state";

export type HoldAction = "start" | "drive" | "wait" | "stop" | "idle";

// ---------------- Richtung, Tempo, Grenzen ----------------

export interface TravelEnv {
  travel: number[];     // $130/$131/$132 in mm (≤ 0 oder NaN = unbekannt)
  homeDirMask: number;  // $23
  pulloff: number;      // $27
  homed: boolean;       // referenziert? Sonst ist die Maschinen-Position nur ein Zählerstand
  unsure?: boolean;     // Referenzfahrt nur vermutet (FluidNC): nahe 0 gilt der Verfahrweg als unbekannt
  mpos: number[];
  wpos: number[];
}

export interface Edge { axis: number; why: "bed" | "travel"; reached: boolean }

export interface HoldStep {
  line: string;        // "" = an der Grenze geht nichts mehr
  delta: number[];
  end: number[];       // Ziel dieses Schritts (Start für den nächsten)
  feed: number;
  edges: Edge[];       // wo gekürzt wurde (für eine Meldung)
}
