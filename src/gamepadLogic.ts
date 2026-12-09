/**
 * GAMEPAD – Werte, Typen und Startwerte. Die Regeln selbst (Stick -> Geschwindigkeit -> kurzer Jog-Schritt, Totmann,
 * Tastenbelegung) rechnet nur Rust (src-tauri/src/jogrules.rs, gerufen über jogRulesRust.ts). Lesen des Gamepads und
 * Senden macht gamepad.ts, die Anzeige ui/gamepadPanel.ts.
 *
 * Warum kurze Schritte? GRBL kennt kein „fahre, bis ich Stopp sage“. Also wird alle STEP_S ein Stück geschickt,
 * das genau so lang ist, wie die Maschine in dieser Zeit fährt. Beim Loslassen löscht 0x85 die Warteschlange
 * sofort. Reißt die Verbindung ab, kann 0x85 nicht mehr ankommen – dann hält die Maschine von selbst an,
 * sobald die wenigen Schritte in der Warteschlange abgefahren sind.
 */
/** Wie oft das Gamepad gelesen wird */
export const TICK_MS = 50;
/** Länge eines Jog-Schritts in Sekunden Fahrzeit */
export const STEP_S = 0.1;
/** So viele Schritte dürfen unbestätigt unterwegs sein */
export const MAX_INFLIGHT = 4;
/** Nach dem Abbruch (0x85) so lange warten: die Maschine bremst noch, Schritte in dieser Zeit gingen verloren */
export const SETTLE_MS = 150;

/** Geschwindigkeitsstufen als Anteil der Höchstgeschwindigkeit */
export const SPEED_LEVELS = [0.1, 0.25, 0.5, 1];
/** Startstufe: bewusst nicht die schnellste und nicht gespeichert */
export const DEFAULT_LEVEL = 1;

export const ACTIONS = ["startPause", "stop", "home", "zeroXY", "zeroZ", "speedUp", "speedDown", "zUp", "zDown"] as const;
export type GamepadAction = typeof ACTIONS[number];

export interface GamepadConfig {
  enabled: boolean;
  deadman: number;     // Knopf-Nummer, die beim Fahren gehalten werden muss
  deadzone: number;    // 0.05 … 0.5
  maxFeed: number;     // X/Y in mm/min
  maxFeedZ: number;    // Z in mm/min
  buttons: Record<GamepadAction, number>; // -1 = nicht belegt
}

/** Nummern nach der „Standard“-Belegung der Gamepad-Schnittstelle (Xbox / PlayStation) */
export const BUTTON_NAMES = ["A / ✕", "B / ○", "X / □", "Y / △", "LB / L1", "RB / R1", "LT / L2", "RT / R2", "Back / Share", "Start / Options", "LS / L3", "RS / R3", "↑", "↓", "←", "→", "Home"];
export const BUTTON_COUNT = 20;

export function buttonLabel(i: number): string {
  return BUTTON_NAMES[i] ? `${i} · ${BUTTON_NAMES[i]}` : String(i);
}

/** Startwert (ausgeschaltet), bis Rust die gespeicherten Einstellungen geprüft hat */
export function defaultConfig(): GamepadConfig {
  return {
    enabled: false, deadman: 4, deadzone: 0.15, maxFeed: 2000, maxFeedZ: 500,
    buttons: { startPause: 9, stop: 1, home: 3, zeroXY: 2, zeroZ: 0, speedUp: 12, speedDown: 13, zUp: -1, zDown: -1 },
  };
}

export interface GamepadContext {
  connected: boolean;
  protocol: string;
  state: string;       // Idle, Run, Hold, Jog, Alarm …
  jobActive: boolean;
  jobPaused: boolean;
  jobLoaded: boolean;  // G-Code zum Starten vorhanden
  busy: boolean;       // Werkzeugwechsel oder Antasten läuft
  dialog: boolean;     // ein Fenster ist offen
  focused: boolean;    // CNC Craft ist das aktive Fenster
}

export type BlockReason = "notConnected" | "protocol" | "alarm" | "job" | "busy" | "dialog" | "focus" | "state";

export type GamepadCommand = "start" | "pause" | "resume" | "hold" | "home" | "zeroXY" | "zeroZ" | "speedUp" | "speedDown";
