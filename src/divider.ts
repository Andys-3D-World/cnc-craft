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
 * dialogCalc), ebenso die Maße aus dem Box-Generator. Hier bleiben Einstellungen und Typen.
 */
import type { MultiPolygon } from "polygon-clipping";
import type { Relief } from "./joints.ts";
import type { BoxOptions } from "./box.ts";
import { rustNow } from "./wasm/rustNow.ts";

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





let warned = false;
/**
 * Maße aus dem Box-Generator übernehmen (immer als Innenmaße); null = diese Box passt nicht. Rechnet nur Rust (from_box in
 * slotparts.rs); ohne Antwort null – dann bietet das Fenster keine Box an.
 */
export function fromBox(b: BoxOptions): Pick<DividerOptions, "width" | "depth" | "height" | "outside" | "thickness"> | null {
  const r = rustNow<{ box: Pick<DividerOptions, "width" | "depth" | "height" | "outside" | "thickness"> | null }>("genhelp_parts", { op: "dividerFromBox", b });
  if (r && typeof r === "object" && "box" in r) return r.box;
  if (!warned) { warned = true; console.warn("fromBox: no usable answer from Rust (WebAssembly)"); }
  return null;
}
