/**
 * FORMBOX: Kiste in beliebiger Form (Herz, Stern, Buchstabe, Ziffer, eigene Form …). Fenster: editor/shapeBoxGen.ts
 *
 * Herzstück ist eine Wand entlang einer beliebigen geschlossenen Mittellinie – in zwei Bauarten:
 *   flex      ein Streifen je Kontur, in den Biegungen mit Biegescharnier (nur Laser). Stoß mit Puzzle-Verschluss.
 *   segments  gerade Wandstücke, die innen an den Knicken aneinanderstoßen (Laser und Fräse, mit Dogbones).
 * Beide stecken mit Zapfen in Schlitzen von Boden und Ring. Löcher in der Form (A, O, 8 …) bekommen eine eigene innere Wand.
 *
 * Aufbau von außen nach innen: Plattenrand – Rand (rim) – Wand (t, Mittellinie in der Mitte) – Ring – Öffnung.
 * Alle Platten haben dasselbe Koordinatensystem; die Schlitze in Boden und Ring liegen deckungsgleich.
 *
 * Flex-Streifen: Die Seite, die auf dem Bett oben liegt, zeigt nach außen, die Oberkante bleibt oben.
 *
 * Gerechnet wird nur in Rust (shapebox.rs: die Kiste über shape_box_check, die Grundform über ornament_parts, Maßstab und
 * Packen eigener Umrisse über genhelp_parts). Hier bleiben Arten, Listen und das Lesen gespeicherter Umrisse. Alles in mm, Y nach oben.
 */
import polygonClipping from "polygon-clipping";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import { type XY } from "./joints.ts";
import { type Panel } from "./box.ts";
import { rustNow } from "./wasm/rustNow.ts";

type P = { x: number; y: number };

export type WallKind = "flex" | "segments";
export const WALL_KINDS: WallKind[] = ["flex", "segments"];

export interface ShapeBoxOptions {
  area: MultiPolygon;  // Form (Maßstab mm), Außenkante der Platte ungefähr hier
  h: number;           // Gesamthöhe außen (Boden bis Oberkante Ring)
  t: number;           // Materialstärke
  kerf: number;        // Schnittspalt
  finger: number;      // gewünschte Zapfenlänge
  wall: WallKind;
  lid: boolean;        // Stülpdeckel aus zwei Platten
  rim: number;         // Plattenrand außerhalb der Wand
  bend: number;        // Flex: kleinster Biegeradius der Wand-Mittellinie
  tool: number;        // Wandstücke: Fräser Ø für Dogbones (0 = Laser)
}

/** Eine Wand (eine Kontur) – für Prüfungen und Anzeige */
export interface WallInfo { loop: P[]; length: number; tabs: number; tabLen: number[]; slotLen: number[] }

export interface ShapeBoxResult {
  panels: Panel[];
  walls: WallInfo[];
  error: string;       // Text-Schlüssel, leer = passt
  dropped: number;     // Teile der Form, die wegfallen (z. B. i-Punkt)
  W: number; D: number; H: number;
  longest: number;     // längstes Teil (Flex-Streifen können länger als das Bett werden)
}

// ---------- Formen ----------

export type ShapeKind = "circle" | "oval" | "triangle" | "square" | "pentagon" | "hexagon" | "octagon" | "heart" | "star" | "arch"
  | "tree" | "bell" | "ball" | "mitten" | "stocking" | "sweater" | "snowman" | "house"
  | "egg" | "bunny" | "pumpkin" | "ghost" | "flower" | "sun" | "shell" | "leaf" | "acorn" | "mushroom" | "letter" | "custom";
export const SHAPE_GROUPS: Record<string, ShapeKind[]> = {
  basic: ["circle", "oval", "triangle", "square", "pentagon", "hexagon", "octagon", "heart", "star", "arch"],
  christmas: ["tree", "bell", "ball", "mitten", "stocking", "sweater", "snowman", "house"],
  seasons: ["egg", "bunny", "pumpkin", "ghost", "flower", "sun", "shell", "leaf", "acorn", "mushroom"],
  own: ["letter", "custom"],
};
export const SHAPE_KINDS: ShapeKind[] = Object.values(SHAPE_GROUPS).flat();
/** Formen, deren Name schon beim Deko-Anhänger steht */
const ORNAMENT_NAMED: ShapeKind[] = ["heart", "star", "arch", "tree", "bell", "ball", "egg", "bunny", "pumpkin", "ghost", "flower", "sun", "shell", "leaf", "acorn", "mushroom"];
export const shapeLabelKey = (k: ShapeKind) => (ORNAMENT_NAMED.includes(k) ? "orn.shape." : "fbx.shape.") + k;

/** Rohform (beliebiger Maßstab). letter und custom kommen von außen – rechnet Rust (shapebox.rs) */
export function shapeOutline(k: ShapeKind, points = 5): MultiPolygon {
  const r = rustNow<MultiPolygon>("ornament_parts", { op: "shapeOutline", kind: k, points });
  if (!Array.isArray(r)) throw new Error("ornament_parts shapeOutline: Rust (WebAssembly) is not available");
  return r;
}

const warned = new Set<string>();
/** Antwort aus Rust (genhelp_parts), ohne brauchbare Antwort eine leere Liste – dann gibt es keine eigene Form */
function helper<T>(op: string, args: Record<string, unknown>): T | [] {
  const r = rustNow<T>("genhelp_parts", { op, ...args });
  if (Array.isArray(r)) return r;
  if (!warned.has(op)) { warned.add(op); console.warn(`${op}: no usable answer from Rust (WebAssembly)`); }
  return [];
}

/** Form auf Breite w (und Tiefe d; d = 0: Seitenverhältnis behalten) bringen, unten links auf (0, 0) – rechnet Rust (sized_area) */
export function sizedArea(m: MultiPolygon, w: number, d = 0): MultiPolygon {
  return helper<MultiPolygon>("sizedArea", { m, w, d });
}

/** Umrisse in Einstellungen speichern (Edit with generator) – gerundet und vereinfacht, damit es klein bleibt; rechnet Rust (pack_area) */
export function packArea(m: MultiPolygon, maxPts = 700): number[][][] {
  return helper<number[][][]>("packArea", { m, maxPts });
}

/** Gespeicherten Umriss prüfen und wieder zu einer Fläche machen (kann aus einer fremden Projektdatei stammen) */
export function unpackArea(raw: unknown): MultiPolygon {
  if (!Array.isArray(raw)) return [];
  const rings: Polygon[] = [];
  for (const r of raw.slice(0, 60)) {
    if (!Array.isArray(r)) continue;
    const pts = r.filter(q => Array.isArray(q) && Number.isFinite(q[0]) && Number.isFinite(q[1])).slice(0, 2000).map(q => [q[0], q[1]] as XY);
    if (pts.length >= 3) rings.push([[...pts, pts[0]]]);
  }
  if (!rings.length) return [];
  try { return rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1)); } catch { return []; }
}
