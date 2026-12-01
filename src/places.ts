/**
 * FESTE SPANNPLÄTZE: Typen und Grenzen. Gerechnet wird nur in Rust (src-tauri/src/places.rs, über placesRust.ts;
 * Tests in tests/places.test.ts und tests/placesRust.test.ts)
 *
 * Ein Platz ist eine feste Stelle der Maschine in MASCHINEN-Koordinaten (gezählt ab der Referenzfahrt): die Ecke am
 * Anschlag oder an der festen Backe eines Schraubstocks. Das Rohteil liegt immer mit derselben Ecke dort an.
 * Aus Platz + Rohteil-Maßen folgt der X/Y-Nullpunkt. Z gehört nie dazu: das ändert sich mit Werkzeug und Materialdicke.
 *
 * Es fährt nichts: der Nullpunkt wird mit G10 L20 aus der aktuellen Stelle gerechnet (so zählt auch ein G92 richtig mit).
 */
export type Corner = "bl" | "br" | "tl" | "tr";
export const CORNERS: Corner[] = ["tl", "tr", "bl", "br"];
export type PlaceKind = "stop" | "vise";
/** Spannrichtung des Schraubstocks: die Backen drücken entlang Y oder entlang X */
export type ClampAxis = "y" | "x";
export interface XY { x: number; y: number }
/** Rohteil in Zeichnungs-Koordinaten (mm): linke untere Ecke und Größe */
export interface Rect { x: number; y: number; w: number; h: number }

export interface Place {
  id: string;
  name: string;
  mode: string;        // Maschinenart
  machine: string;     // Maschinen-Profil ("" = ohne)
  x: number; y: number; // Maschinen-Koordinaten der festen Ecke
  corner: Corner;      // diese Ecke des Rohteils liegt dort an
  wcs: string;         // "" = das gerade gewählte System, sonst G54 … G59
  kind: PlaceKind;
  clamp: ClampAxis;
  jawW: number;        // Breite der Backen
  jawD: number;        // Dicke der Backen
  jawOff: number;      // so weit steht die Backe über die feste Ecke hinaus
  jawZ: number;        // Oberkante der Backen über der Material-Oberseite (negativ = darunter)
}

export const MAX_PLACES = 40, MAX_PLACE_NAME = 40;
export const JAW_DEFAULTS = { clamp: "y" as ClampAxis, jawW: 100, jawD: 20, jawOff: 0, jawZ: -5 };
export type ZeroBlock = "connect" | "grbl" | "rotary" | "back" | "busy" | "home" | "inch" | "noRust" | "";
