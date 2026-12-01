/**
 * LASER-TESTKARTE – Einstellungen, Typen und das Ablesen der fertigen Karte. Die Karte selbst baut nur Rust
 * (testcard.rs, im Fenster als WebAssembly: editor/testCardGen.ts)
 *
 * Ein Stück Material, einmal lasern, mehrere Felder: Damit liest man ab, welche Werte auf der EIGENEN Maschine passen.
 * Es gibt bewusst keine Wertetabelle: Alles, was später gespeichert wird, kommt von den Feldern, die wirklich auf der Karte waren.
 *
 * Jedes Feld trägt seine Werte in shape.laserOverride (wie beim Testraster) und cardCell = wo es auf der Karte liegt.
 * Reihenfolge: stage in laserOverride (siehe STAGE) – gilt unabhängig davon, wie die Ebenen in der Liste stehen.
 *
 * Fokus-Leiter: fährt Z selbst. Nur aufwärts, kleine Schritte, jeder Schritt fährt danach zurück auf den Start (laserCam.ts).
 */
import type { GridLabel } from "./materialGrid.ts";

export interface Pt { x: number; y: number }

export const PANEL_IDS = ["engrave", "cut", "interval", "wedge", "threshold", "scan", "kerf", "text", "hinge", "air", "repeat", "ruler", "focus"] as const;
export type PanelId = typeof PANEL_IDS[number];
export const LASER_TYPES = ["diode", "co2", "fiber", "other"] as const;

export interface TestCardOptions {
  laserType: string; laserW: number;
  cardW: number; cardH: number;
  material: string; thickness: number; machine: string;
  header: boolean; outline: boolean;
  panels: string[];
  ePMin: number; ePMax: number; eCols: number; eSMin: number; eSMax: number; eRows: number; interval: number;
  cPMin: number; cPMax: number; cCols: number; cSMin: number; cSMax: number; cRows: number; cutAir: boolean;
  refPower: number; refSpeed: number;   // feste Werte der Gravur-Felder außerhalb des Rasters
  cutPower: number; cutSpeed: number;   // feste Werte für Kerf, Scharnier und Umriss
  iMin: number; iMax: number;
  scanMax: number; kerfMax: number;
  textPower: number; textSpeed: number;
  cell: number;
  focusStep: number; focusSteps: number; zConfirmed: boolean;
}

export const DEFAULT_CARD: TestCardOptions = {
  laserType: "diode", laserW: 10, cardW: 170, cardH: 150, material: "", thickness: 3, machine: "", header: true, outline: true,
  panels: PANEL_IDS.filter(p => p !== "focus"),
  ePMin: 20, ePMax: 100, eCols: 6, eSMin: 1000, eSMax: 6000, eRows: 5, interval: 0.1,
  cPMin: 60, cPMax: 100, cCols: 5, cSMin: 150, cSMax: 750, cRows: 4, cutAir: true,
  refPower: 40, refSpeed: 3000, cutPower: 100, cutSpeed: 300,
  iMin: 0.05, iMax: 0.3, scanMax: 0.3, kerfMax: 0.3,
  textPower: 20, textSpeed: 2000, cell: 6,
  focusStep: 0.5, focusSteps: 5, zConfirmed: false
};

/** Reihenfolge auf der Maschine: erst alles Gravierte, dann Linien, dann Schnitte von innen nach außen */
export const STAGE = { text: 0, repeatA: 1, engrave: 2, repeatB: 3, lines: 4, cutInner: 5, outline: 6 } as const;

export type Role = "text" | "engrave" | "line" | "cut";
export interface Ov { power: number; speed: number; interval: number; stage: number; air?: boolean; scanMm?: number; zOff?: number }
/** Lage eines Feldes auf der Karte; v = gemessener Wert (Kerf, Versatz, Linienabstand …) */
export interface Cell { p: string; r: number; c: number; v?: number }
export type Item =
  | { kind: "poly"; pts: Pt[]; closed: boolean; role: Role; ov: Ov; cell?: Cell }
  | { kind: "text"; text: string; x: number; y: number; h: number; align: GridLabel["align"]; rot?: boolean; ov: Ov };

export interface Panel { id: PanelId; w: number; h: number; items: Item[] }
export interface Placed { id: PanelId; x: number; y: number; w: number; h: number }
export interface CardResult { items: Item[]; placed: Placed[]; left: PanelId[]; scale: number; focusRefused: boolean }

export const KERF_TAB = 4;    // Breite des Stegs am Probestück in mm

/** Blöcke im G-Code: ohne Stufe wie bisher zuerst, danach die Karte nach Stufen. Ohne Karte unverändert */
export function orderByStage<T extends { cardStage?: number }>(blocks: T[]): T[] {
  if (!blocks.some(b => b.cardStage !== undefined)) return blocks;
  const card = blocks.filter(b => b.cardStage !== undefined).map((b, i) => ({ b, i })).sort((a, b) => a.b.cardStage! - b.b.cardStage! || a.i - b.i).map(x => x.b);
  return [...blocks.filter(b => b.cardStage === undefined), ...card];
}

// =====================================================================
// NACH DEM LASERN: bestes Feld ablesen
// =====================================================================

export interface ReadCell { r: number; c: number; power: number; speed: number; interval: number; air: boolean; v?: number; scanMm?: number; zOff?: number }

/** Felder eines Bereichs aus den Formen der Karte lesen – nur, was wirklich dort liegt. Formen können aus fremden Dateien kommen */
export function readCells(shapes: any[], panel: string): ReadCell[] {
  const seen = new Map<string, ReadCell>();
  const n = (v: any, min: number, max: number) => { const x = Number(v); return Number.isFinite(x) && x >= min && x <= max ? x : NaN; };
  for (const s of shapes) {
    const c = s?.cardCell, o = s?.laserOverride;
    if (!c || !o || c.p !== panel) continue;
    const power = n(o.power, 0, 100), speed = n(o.speed, 1, 100000), interval = n(o.interval, 0.01, 10), r = n(c.r, 0, 99), col = n(c.c, 0, 99);
    if ([power, speed, interval, r, col].some(Number.isNaN)) continue;
    const v = Number(c.v), scan = Number(o.scanMm), z = Number(o.zOff);
    seen.set(`${r}|${col}`, { r, c: col, power, speed, interval, air: o.air === true,
      ...(Number.isFinite(v) ? { v } : {}), ...(Number.isFinite(scan) ? { scanMm: scan } : {}), ...(Number.isFinite(z) ? { zOff: z } : {}) });
  }
  return [...seen.values()].sort((a, b) => a.r - b.r || a.c - b.c);
}

/** Werte der Vorlage aus dem gewählten Feld. interval: Wert aus dem Linienabstand-Bereich, falls dort eines gewählt wurde */
export function presetFromCell(cell: ReadCell, kind: "engrave" | "cut", o: { material: string; thickness: number }, name: string, note: string, interval?: ReadCell): Record<string, unknown> {
  return {
    name, mode: kind === "engrave" ? "fill" : "line", power: cell.power, speed: cell.speed, fillPower: cell.power, fillSpeed: cell.speed,
    passes: 1, interval: interval?.v ?? cell.interval, angle: 0, air: cell.air, leadIn: 0,
    material: String(o.material).slice(0, 60), thickness: o.thickness, notes: note
  };
}

/** Name der Vorlage: Material, Dicke, Art, Werte */
export function presetName(material: string, thickness: number, kindText: string, cell: ReadCell): string {
  const m = material.trim() || "?";
  return `${m} ${thickness > 0 ? thickness + " mm " : ""}${kindText} ${cell.power} % ${cell.speed} mm/min`.slice(0, 120);
}



/** Gemessene Schnittbreite in die gespeicherten Werte eines Generators schreiben. nested: Werte liegen je Variante (Vogelhaus) */
export function withKerf(raw: string | null, kerf: number, nested: string[] = []): string {
  let s: any = {};
  try { s = JSON.parse(raw || "{}"); } catch { s = {}; }
  if (!s || typeof s !== "object" || Array.isArray(s)) s = {};
  if (nested.length) for (const k of nested) s[k] = { ...(s[k] && typeof s[k] === "object" ? s[k] : {}), kerf };
  else s.kerf = kerf;
  return JSON.stringify(s);
}
