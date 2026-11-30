/**
 * FACHTEILER: Einsatz aus gesteckten Stegen, der eine Kiste oder Schublade in Fächer teilt (Fenster: editor/dividerGen.ts)
 *
 * Jede Kreuzung ist halb/halb eingeschnitten, deshalb enden alle Oberkanten bündig:
 *   Längsstege (laufen in der Breite): Schlitze von oben bis zur halben Höhe
 *   Querstege (laufen in der Tiefe):   Schlitze von unten bis zur halben Höhe – werden von oben aufgesteckt
 * Schlitzbreite = Materialdicke + Spiel. Mit Rahmen sind die vier Außenwände einfach weitere Stege: alle Teile sind dann
 * Breite/Tiefe + 2 Dicken lang, und die Ecken sind ebenfalls halb/halb überblattet (Schlitz läuft am Ende aus).
 *
 * Laser: Schnittspalt wie in box.ts – das Teil wird rundum um kerf/2 größer gezeichnet, die Schlitze dadurch enger.
 * Fräse: der CAM versetzt den Weg selbst; hier kommen nur Dogbones an die Schlitz-Gründe.
 *
 * Nur Geometrie (Tests: `npm test`). Alles in mm, Y nach oben. Teil: x = Länge, y = Höhe.
 *
 * Die Teile selbst rechnet nur noch Rust (src-tauri/src/slotparts.rs – in der App und als WebAssembly, dividerGen.ts über
 * dialogCalc). Hier bleiben Einstellungen, Maße und das Lesen der eigenen Fachbreiten.
 */
import type { MultiPolygon } from "polygon-clipping";
import type { Relief } from "./joints.ts";
import { outerSize, type BoxOptions, type BoxType } from "./box.ts";

export type DividerOuter = "none" | "frame" | "tray"; // nur Stege / mit Rahmen / Rahmen + Boden
export const DIVIDER_OUTERS: DividerOuter[] = ["none", "frame", "tray"];

export interface DividerOptions {
  width: number;         // Breite der Kiste (mm)
  depth: number;         // Tiefe der Kiste (mm)
  height: number;        // Höhe der Kiste (mm)
  outside: boolean;      // Maße sind Außenmaße
  wall: number;          // Wandstärke der Kiste (nur Außenmaße ohne Rahmen; Rahmen: Materialdicke)
  thickness: number;     // Materialdicke (mm)
  cols: number;          // Fächer in der Breite
  rows: number;          // Fächer in der Tiefe
  colSizes: string;      // eigene Fachbreiten, z. B. "40; 60; *" (leer = alle gleich)
  rowSizes: string;      // eigene Fachtiefen
  clearance: number;     // Spiel im Schlitz (mm)
  gap: number;           // Luft je Seite zwischen Steg und Kistenwand (mm, nur ohne Rahmen)
  kerf: number;          // Schnittspalt (Laser, mm)
  tool: number;          // Fräser-Ø (0 = Laser)
  relief: Relief;        // Dogbones an den Schlitz-Gründen
  dividerHeight: number; // eigene Steghöhe (0 = so hoch wie die Kiste innen)
  outer: DividerOuter;
}

export type DividerKind = "long" | "cross" | "wallLong" | "wallCross" | "base";

export interface DividerPart {
  kind: DividerKind;
  area: MultiPolygon;
  w: number;
  h: number;
  slots: number[];        // Schlitz-Mitten, von der linken Kante des Teils gemessen
  from: "top" | "bottom" | null; // Schlitze von oben oder unten
}

/** Meldung: Schlüssel für t() + Werte */
export interface DividerMsg { key: string; vars?: Record<string, number> }

export interface DividerResult {
  parts: DividerPart[];
  inner: { w: number; d: number; h: number }; // Platz in der Kiste
  outerSize: { w: number; d: number; h: number }; // Einsatz fertig zusammengesteckt
  colSizes: number[];  // Fachbreiten
  rowSizes: number[];  // Fachtiefen
  xLines: number[];    // Mitten der Querstege in der Breite, von der Innenwand gemessen
  yLines: number[];    // Mitten der Längsstege in der Tiefe, von der Innenwand gemessen
  slotW: number;       // Schlitzbreite am fertigen Teil
  slotDepth: number;   // Schlitztiefe am fertigen Teil (halbe Höhe)
  partH: number;       // Höhe der Stege
  errors: DividerMsg[];   // damit geht es nicht – nichts aufs Bett legen
  warnings: DividerMsg[]; // geht, aber bitte prüfen
}

/**
 * "40; 60; *" lesen: Trennzeichen ist ; oder Leerzeichen, Komma ist das Dezimalzeichen, * = teilt sich den Rest.
 * null bei Tippfehlern oder Werten ≤ 0, [] bei leerem Text.
 */
export function parseSizes(s: string): (number | null)[] | null {
  const parts = s.trim().split(/[;\s]+/).filter(Boolean);
  const out: (number | null)[] = [];
  for (const p of parts) {
    if (p === "*") { out.push(null); continue; }
    if (!/^\d*[.,]?\d+$/.test(p)) return null;
    const v = parseFloat(p.replace(",", "."));
    if (!(v > 0)) return null;
    out.push(v);
  }
  return out;
}

/**
 * Fachgrößen bestimmen, sodass Fächer + Stege genau den Platz füllen.
 * Feste Größen ohne * und mit anderer Summe werden gleichmäßig gestreckt (dazu kommt eine Warnung).
 */
export function resolveSizes(text: string, count: number, space: number, t: number): { sizes: number[]; bad: boolean; given: number | null } {
  const n = Math.max(1, Math.round(count));
  const equal = (k: number) => { const c = (space - (k - 1) * t) / k; return Array.from({ length: k }, () => c); };
  const parsed = parseSizes(text);
  if (parsed === null) return { sizes: equal(n), bad: true, given: null };
  if (parsed.length === 0) return { sizes: equal(n), bad: false, given: null };
  const k = parsed.length;
  const room = space - (k - 1) * t;
  const fixed = parsed.reduce<number>((a, v) => a + (v ?? 0), 0);
  const stars = parsed.filter(v => v === null).length;
  if (stars > 0) {
    const rest = (room - fixed) / stars;
    return { sizes: parsed.map(v => v ?? rest), bad: false, given: null };
  }
  if (Math.abs(fixed - room) < 0.01) return { sizes: parsed as number[], bad: false, given: null };
  return { sizes: (parsed as number[]).map(v => v * room / fixed), bad: false, given: fixed + (k - 1) * t };
}

/** Mitten der Stege zwischen den Fächern, von der Innenwand gemessen */
export function linePositions(sizes: number[], t: number): number[] {
  const out: number[] = [];
  let p = 0;
  for (let i = 0; i < sizes.length - 1; i++) { p += sizes[i]; out.push(p + t / 2); p += t; }
  return out;
}

/** Platz in der Kiste aus den eingegebenen Maßen */
export function innerSize(o: DividerOptions): { w: number; d: number; h: number } {
  if (!o.outside) return { w: o.width, d: o.depth, h: o.height };
  const wall = o.outer === "none" ? o.wall : o.thickness;
  const floor = o.outer === "frame" ? 0 : wall;
  return { w: o.width - 2 * wall, d: o.depth - 2 * wall, h: o.height - floor };
}

/** Box-Arten mit rechteckigem, oben offenem oder ganz normalem Innenraum – die anderen haben Einbauten oder andere Formen */
const BOX_OK: BoxType[] = ["closed", "open", "handle", "drawer", "lidbox", "planter", "scoop", "coin", "tissue", "lantern"];

/** Maße aus dem Box-Generator übernehmen (immer als Innenmaße) */
export function fromBox(b: BoxOptions): Pick<DividerOptions, "width" | "depth" | "height" | "outside" | "thickness"> | null {
  const type = b.type || (b.lid ? "closed" : "open");
  if (!BOX_OK.includes(type) || !(b.t > 0)) return null;
  const { W, D, H } = outerSize(b);
  const lidded = type === "closed" || type === "lantern" || type === "coin" || type === "tissue";
  const w = W - 2 * b.t, d = D - 2 * b.t, h = H - (lidded ? 2 : 1) * b.t;
  if (!(w > 0) || !(d > 0) || !(h > 0)) return null;
  return { width: w, depth: d, height: h, outside: false, thickness: b.t };
}
