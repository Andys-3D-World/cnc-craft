/**
 * PRALINEN-HALTER: kleine Schichten-Anhänger aus Holz für Pralinen oder Schokolade (Fenster: editor/candyHolderGen.ts)
 *
 * Aufbau von vorn nach hinten: Front (Form mit Motiv/Gravur und Fenster), Mittelschichten (Tasche für die Füllung, ihre Anzahl
 * folgt aus Fülltiefe und Materialstärke), Rückwand (geschlossen). Das Aufhänge-Loch geht durch alle Schichten.
 *
 * Haltesteg (Variante): Die Tasche ist um die Steghöhe nach unten länger als das Fenster in der Front. Die Füllung passt durch
 * das Fenster, rutscht nach unten hinter den stehen gebliebenen Rand der Front und kann vorn nicht mehr herausfallen.
 *
 * Zweite Bauart „Faltstreifen“ (flex): ein einziger Streifen aus Vorderseite, Biegezone, Boden, Biegezone, Rückseite. Er wird zu einem
 * Zelt gefaltet und oben mit dem Band durch beide Löcher zugebunden; zum Nachfüllen Band aufmachen. Die Seiten sind offen, zwei
 * aufgeleimte Seitenstege halten kleine Süßigkeiten. Das Muster der Biegezonen kommt aus livingHinge.ts.
 *
 * Die Formen kommen aus ornament.ts. Alle Prüfungen messen an der echten Kontur, nicht am umgebenden Rechteck.
 * Nur Geometrie, ohne Oberfläche (Tests: `npm test`). Alles in mm, Y nach oben.
 */
import { rustNow } from "./wasm/rustNow.ts";
import type { MultiPolygon } from "polygon-clipping";
import { inRegion, type ScoreLine, type XY } from "./nameConnect.ts";
import { ORNAMENT_DECOS, ORNAMENT_SHAPES, ORNAMENT_TOPPERS, type OrnamentDeco, type OrnamentHanger,
  type OrnamentShape, type OrnamentTopper } from "./ornament.ts";
import { THEMES, type Theme } from "./themes.ts";
import { matchDefaults } from "./editor/genRun.ts";

export type CandyFill = "round" | "rect";
export type CandyInner = "engrave" | "score";
export type CandyBuild = "flex" | "layers";
export const CANDY_BUILDS: CandyBuild[] = ["flex", "layers"];
export const CANDY_HANGERS: OrnamentHanger[] = ["hole", "ring", "none"];
export const CANDY_INNERS: CandyInner[] = ["engrave", "score"];
export const CANDY_MAX_COUNT = 6;
export const CANDY_MAX_MIDDLE = 30;

export interface CandyOptions {
  build: CandyBuild;
  bandLen: number;      // Faltstreifen: Länge einer Biegezone
  shape: OrnamentShape;
  points: number;       // Zacken beim Stern
  topper: OrnamentTopper;
  deco: OrnamentDeco;   // kleine Motive auf der Front (graviert)
  size: number;         // Höhe der Form
  thickness: number;    // Materialstärke
  fill: CandyFill;
  diameter: number;     // runde Praline
  fillW: number;        // Riegel: Breite
  fillH: number;        // Riegel: Höhe
  depth: number;        // Fülltiefe
  clearance: number;    // Spiel: kommt einmal auf jedes Maß
  count: number;        // Anzahl Öffnungen
  bar: boolean;         // Haltesteg
  barH: number;         // Höhe des Stegs
  hanger: OrnamentHanger;
  holeD: number;
  inner: CandyInner;
  textSize: number;     // Schrift in % des freien Felds
  router: boolean;      // Fräse: Innenecken brauchen den Radius des Fräsers
}

export interface CandySettings extends CandyOptions { theme: Theme; text: string; line2: string; font: string; bold: boolean }

export const CANDY_DEFAULTS: CandySettings = { build: "flex", bandLen: 14, theme: "christmas", shape: "ball", points: 5, topper: "none", deco: "none", size: 90, thickness: 3, fill: "round", diameter: 30,
  fillW: 40, fillH: 20, depth: 9, clearance: 0.5, count: 1, bar: false, barH: 6, hanger: "hole", holeD: 4, inner: "engrave", textSize: 100, router: false,
  text: "", line2: "", font: "Pacifico", bold: false };

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Einstellungen prüfen (können aus einer fremden Projektdatei stammen) */
export function candySettings(raw: any): CandySettings {
  const o: CandySettings = { ...CANDY_DEFAULTS, ...matchDefaults(CANDY_DEFAULTS, raw) };
  o.points = Math.round(clamp(o.points, 5, 12));
  o.size = clamp(o.size, 20, 1000);
  o.thickness = clamp(o.thickness, 0.5, 30);
  o.diameter = clamp(o.diameter, 3, 500);
  o.fillW = clamp(o.fillW, 3, 500);
  o.fillH = clamp(o.fillH, 3, 500);
  o.depth = clamp(o.depth, 0.5, 200);
  o.clearance = clamp(o.clearance, 0, 5);
  o.count = Math.round(clamp(o.count, 1, CANDY_MAX_COUNT));
  o.barH = clamp(o.barH, 1, 100);
  o.bandLen = clamp(o.bandLen, 4, 100);
  if (!CANDY_BUILDS.includes(o.build)) o.build = "flex";
  o.holeD = clamp(o.holeD, 1, 30);
  o.textSize = clamp(o.textSize, 20, 100);
  if (!ORNAMENT_SHAPES.includes(o.shape)) o.shape = CANDY_DEFAULTS.shape;
  if (!ORNAMENT_TOPPERS.includes(o.topper)) o.topper = "none";
  if (!ORNAMENT_DECOS.includes(o.deco)) o.deco = "none";
  if (!THEMES.includes(o.theme)) o.theme = CANDY_DEFAULTS.theme;
  if (o.fill !== "rect") o.fill = "round";
  if (!CANDY_HANGERS.includes(o.hanger)) o.hanger = "hole";
  if (!CANDY_INNERS.includes(o.inner)) o.inner = "engrave";
  for (const k of ["text", "line2", "font"] as const) o[k] = o[k].slice(0, 60);
  return o;
}

/** Anzahl Mittelschichten: Fülltiefe + Spiel, auf ganze Schichten aufgerundet */
export function middleLayers(depth: number, clearance: number, thickness: number): number {
  return Math.max(1, Math.ceil((depth + clearance) / thickness - 1e-9));
}

/** Mindestwand um die Tasche, damit nichts bricht */
export const minWall = (thickness: number) => 2 * thickness;

/** Fenstergröße in der Front (Füllung + Spiel) */
export const windowSize = (o: CandyOptions) => (o.fill === "round"
  ? { w: o.diameter + o.clearance, h: o.diameter + o.clearance }
  : { w: o.fillW + o.clearance, h: o.fillH + o.clearance });

/** Größte Eckenrundung, bei der eine eckige Füllung mit diesem Spiel noch ganz hineinpasst */
export const safeCornerR = (clearance: number) => clearance * (1 + Math.SQRT1_2);
// ---------- Abstände: eine Öffnung ist ein abgerundetes Rechteck = „Kern“ (Rechteck, auch zu Strecke/Punkt entartet) + Radius ----------
export interface Cell { cx: number; cy: number; hw: number; hh: number; r: number }
type Seg = [XY, XY];

/** Abstand zweier Strecken (0, wenn sie sich kreuzen) */
function segSeg(a: XY, b: XY, c: XY, d: XY): number {
  const cr = (p: XY, q: XY, s: XY) => (q[0] - p[0]) * (s[1] - p[1]) - (q[1] - p[1]) * (s[0] - p[0]);
  const d1 = cr(a, b, c), d2 = cr(a, b, d), d3 = cr(c, d, a), d4 = cr(c, d, b);
  if (((d1 > 0) !== (d2 > 0)) && ((d3 > 0) !== (d4 > 0))) return 0;
  const pt = (p: XY, q: XY, s: XY) => {
    const vx = s[0] - q[0], vy = s[1] - q[1], l = vx * vx + vy * vy;
    const u = l > 0 ? clamp(((p[0] - q[0]) * vx + (p[1] - q[1]) * vy) / l, 0, 1) : 0;
    return Math.hypot(p[0] - q[0] - u * vx, p[1] - q[1] - u * vy);
  };
  return Math.min(pt(a, c, d), pt(b, c, d), pt(c, a, b), pt(d, a, b));
}

/** Abstand einer Strecke zum Rand einer Öffnung; negativ, wenn sie hineinragt */
function cellSegGap(cell: Cell, a: XY, b: XY): number {
  const kx = cell.hw - cell.r, ky = cell.hh - cell.r;
  const inCore = (p: XY) => Math.abs(p[0] - cell.cx) <= kx && Math.abs(p[1] - cell.cy) <= ky;
  if (inCore(a) || inCore(b)) return -cell.r;
  const x0 = cell.cx - kx, x1 = cell.cx + kx, y0 = cell.cy - ky, y1 = cell.cy + ky;
  return Math.min(segSeg(a, b, [x0, y0], [x1, y0]), segSeg(a, b, [x1, y0], [x1, y1]), segSeg(a, b, [x1, y1], [x0, y1]), segSeg(a, b, [x0, y1], [x0, y0])) - cell.r;
}

const segments = (m: MultiPolygon): Seg[] => {
  const out: Seg[] = [];
  for (const p of m) for (const r of p) for (let i = 0, j = r.length - 1; i < r.length; j = i++)
    if (r[i][0] !== r[j][0] || r[i][1] !== r[j][1]) out.push([r[j] as XY, r[i] as XY]);
  return out;
};

/** Kleinster Abstand der Öffnungen zur Kontur; negativ = ragt hinaus oder liegt außerhalb. Misst an der echten Kontur */
export function edgeGap(outline: MultiPolygon, cells: Cell[], segs: Seg[] = segments(outline)): number {
  let best = Infinity;
  for (const c of cells) {
    if (!inRegion(outline, c.cx, c.cy)) return -1e6;  // außerhalb ist immer die schlechteste Lage
    for (const [a, b] of segs) { const d = cellSegGap(c, a, b); if (d < best) best = d; }
  }
  return best;
}

/** Abstand der Öffnungen zum Aufhänge-Loch */
export function holeGap(cells: Cell[], at: XY | undefined, r: number): number {
  if (!at) return Infinity;
  return Math.min(...cells.map(c => cellSegGap(c, at, at) - r));
}

export interface CandyLayout { cols: number; rows: number; pockets: Cell[]; gap: number; wall: number; textBox: TextBox | null }
export interface TextBox { x0: number; y0: number; x1: number; y1: number }

/** Fenster der Front zu einer Tasche: oben in der Tasche, darunter bleibt der Steg stehen */
export function windowOf(pocket: Cell, o: CandyOptions): Cell {
  const bar = o.bar ? o.barH : 0;
  const r = o.fill === "round" ? pocket.hw : pocket.r;
  return { ...pocket, cy: pocket.cy + bar / 2, hh: pocket.hh - bar / 2, r };
}

// ---------- Ergebnis ----------
export interface CandyMsg { level: "error" | "warn"; key: string; vars?: Record<string, string | number> }
export interface CandyPart { kind: "front" | "middle" | "back" | "strip" | "sideBar"; index: number; cut: MultiPolygon; engrave: MultiPolygon; lines: ScoreLine[]; slits?: ScoreLine[] }

/** Faltstreifen: Maße und das gefaltete Profil (Mittellinie von der Bodenmitte bis zur Spitze; X = Tiefe, Y = Höhe) */
export interface FlexInfo { width: number; innerW: number; floor: number; band: number; panel: number; length: number; angle: number; height: number; profile: XY[]; sweet: XY[]; sweetGap: number }

export interface CandyResult {
  parts: CandyPart[];
  middle: number;       // Anzahl Mittelschichten
  total: number;        // Dicke des fertigen Stapels (mm)
  layout: CandyLayout;
  outline: MultiPolygon;
  windows: Cell[];
  sweets: MultiPolygon; // zum Anzeigen in der Vorschau
  holeAt?: XY; holeR: number;
  w: number; h: number;
  flex?: FlexInfo;
  msgs: CandyMsg[];
  ok: boolean;          // keine Fehler
}

/** Kleinste Höhe (auf 5 mm gerundet), mit der die Öffnungen passen; null = auch sehr groß nicht. Rechnet nur Rust
 * (candyholder.rs, sofort in der WebAssembly-Datei) – dafür wird der ganze Halter mehrmals gebaut */
export function suggestSize(o: CandyOptions): number | null {
  const r = rustNow<{ size: number | null }>("candy_suggest", { o });
  if (!r || !("size" in r)) throw new Error("candy_suggest: Rust (WebAssembly) is not available");
  return r.size;
}

/**
 * Faltwinkel: Boden (halbe Länge F/2), dann ein Bogen der Länge B mit dem Drehwinkel β, dann gerade die Seite der Länge L.
 * Die Spitzen treffen sich in der Mitte: F/2 + R·sin β + L·cos β = 0. null = die Seiten sind zu kurz, um sich zu treffen.
 */
export function foldAngle(floor: number, band: number, panel: number): number | null {
  const f = (b: number) => floor / 2 + (band / b) * Math.sin(b) + panel * Math.cos(b);
  let lo = Math.PI / 2, hi = Math.PI * 0.98;
  if (f(hi) > 0) return null;
  for (let i = 0; i < 50; i++) { const m = (lo + hi) / 2; if (f(m) > 0) lo = m; else hi = m; }
  return (lo + hi) / 2;
}

/** Mittellinie des gefalteten Streifens (rechte Hälfte) */
export function foldProfile(floor: number, band: number, panel: number, angle: number): XY[] {
  const R = band / angle, pts: XY[] = [[0, 0], [floor / 2, 0]];
  for (let i = 1; i <= 16; i++) { const a = (angle * i) / 16; pts.push([floor / 2 + R * Math.sin(a), R * (1 - Math.cos(a))]); }
  const [x, y] = pts[pts.length - 1];
  pts.push([x + panel * Math.cos(angle), y + panel * Math.sin(angle)]);
  return pts;
}

/** Luft zwischen Punkten (Süßigkeit, Seitensteg) und der Innenseite des Zelts; negativ = stößt an oder liegt außerhalb */
export function tentGap(profile: XY[], thickness: number, pts: XY[]): number {
  let best = Infinity;
  for (const [x, y] of pts) {
    const ax = Math.abs(x);
    // ab Stelle 2: Die Füllung liegt auf dem Boden, das zählt nicht als Anstoßen
    for (let i = 2; i < profile.length; i++) best = Math.min(best, segSeg([ax, y], [ax, y], profile[i - 1], profile[i]) - thickness / 2);
    // Höhe der Seite an dieser Stelle: darüber (außen) ist kein Innenraum
    let inside = false;
    for (let i = 1; i < profile.length; i++) {
      const p = profile[i - 1], q = profile[i];
      if ((p[1] > y) !== (q[1] > y) && ax < p[0] + ((y - p[1]) * (q[0] - p[0])) / (q[1] - p[1])) inside = true;
    }
    if (!inside) return -1;
  }
  return best;
}
