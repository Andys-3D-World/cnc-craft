/**
 * PLATINE → FORMEN (ohne Oberfläche, Tests in tests/pcb.test.ts und tests/pcbJobRust.test.ts)
 *
 * Dateien erkennen und zuordnen, Platinenkontur finden, alles auf das Bett legen (Rückseite gespiegelt) und daraus normale
 * Formen machen: Isolationsbahnen „auf Linie“, Löcher „Bohren“ bzw. „Innen“, Kontur „Außen“ mit Haltestegen.
 * Gerechnet wird nur in Rust (src-tauri/src/pcbjob.rs, über pcbRust.ts).
 */
import { looksLikeGerber, parseGerber, type Box, type GerberFile } from "./gerber.ts";
import { looksLikeExcellon, parseExcellon, type DrillFile, type Hole, type Slot } from "./excellon.ts";
import type { IsoLine } from "./field.ts";
import type { P } from "../polyOffset.ts";
import { pcbNow } from "./pcbRust.ts";
import { readInRust } from "../importers/importRust.ts";

export type Role = "top" | "bottom" | "outline" | "drill" | "ignore";
export interface PcbFile { name: string; role: Role; gerber?: GerberFile; drill?: DrillFile }

const ROLES: Role[] = ["top", "bottom", "outline", "drill", "ignore"];
/** Rolle aus Datei-Angabe (X2) oder Namen – nur Rust; ohne Antwort wird die Datei nicht genommen ("ignore", in der Liste änderbar) */
export function guessRole(name: string, func: string): Role {
  const r = pcbNow<Role>(["role", name, func]);
  return r && ROLES.includes(r) ? r : "ignore";
}

/** Datei lesen; null = weder Gerber noch Bohrdatei */
export async function readPcbFile(name: string, text: string): Promise<PcbFile | null> {
  // in der App liest Rust die Datei (pcbparse.rs, pcb_parse), sonst das Fenster (gerber.ts, excellon.ts)
  if (looksLikeExcellon(text)) {
    const drill = await readInRust<ReturnType<typeof parseExcellon>>("pcb_parse", { kind: "drill", text }, () => parseExcellon(text));
    if (drill.holes.length || drill.slots.length) return { name, role: "drill", drill };
    return null;
  }
  if (looksLikeGerber(text)) {
    const gerber = await readInRust<ReturnType<typeof parseGerber>>("pcb_parse", { kind: "gerber", text }, () => parseGerber(text));
    return { name, role: guessRole(name, gerber.func), gerber };
  }
  return null;
}

export interface Board { box: Box; loops: P[][]; open: number; holes: Hole[]; slots: Slot[]; source: "outline" | "content" }

/** Platine aus allen zugeordneten Dateien – nur Rust. null = nichts Brauchbares (oder keine Antwort) */
export function boardOf(files: PcbFile[]): Board | null {
  const slim = files.map(f => ({ role: f.role, gerber: f.gerber ? { lines: f.gerber.lines, objs: f.gerber.objs } : null, drill: f.drill ? { holes: f.drill.holes, slots: f.drill.slots } : null }));
  const b = pcbNow<Board>(["board", slim]);
  return b && b.box && Array.isArray(b.loops) && Array.isArray(b.holes) ? b : null;
}

/** Liegen die Löcher auf der Platine? Wenn viele daneben liegen, stimmt das Zahlenformat der Bohrdatei nicht (nur Rust) */
export function holesOff(b: Board): number {
  return pcbNow<number>(["holesOff", b]) ?? 0;
}

type ToolLike = { type: string; diameter: number };
/** Wie wird ein Loch gemacht? drill = Bohrer passt, mill = Fräser kleiner als das Loch, no = geht nicht (nur Rust) */
export function holeMode(d: number, tool: ToolLike | null): "drill" | "mill" | "no" {
  const r = pcbNow<string>(["holeMode", d, tool]);
  return r === "drill" || r === "mill" ? r : "no";
}

/** Werkzeug-Vorschlag für ein Loch: passender Bohrer, sonst gleich großer Fräser, sonst der größte kleinere Fräser (nur Rust) */
export function pickHoleTool<T extends ToolLike & { id: string }>(d: number, tools: T[]): T | null {
  const r = pcbNow<{ id: string }>(["pickHoleTool", d, tools]);
  return r ? tools.find(t => t.id === r.id) ?? null : null;
}

export interface Desc { kind: "iso" | "hole" | "slot" | "outline"; type: "circle" | "polyline"; closed: boolean; pts: P[]; r: number; mode: string; depth: number; toolId: string; tabs: boolean; pass: number }

export interface BuildOpts {
  /** Ecke links unten der Platine auf dem Bett; Rückseite gespiegelt (gewendet um die senkrechte Mittellinie) */
  at: { x: number; y: number };
  mirror: boolean;
  iso: { lines: IsoLine[]; toolId: string; depth: number } | null;
  /** je Loch-Ø (auf 0,01 mm): Werkzeug */
  drill: { tool: (d: number) => { id: string; type: string; diameter: number } | null; depth: number } | null;
  outline: { tool: { id: string; diameter: number }; depth: number; tabs: boolean } | null;
}

/** Alle Formen; skipped = Löcher ohne passendes Werkzeug. Nur Rust; null = keine Antwort (dann wird nichts eingefügt) */
export function buildDescs(b: Board, o: BuildOpts): { descs: Desc[]; skipped: number } | null {
  const drill = o.drill ? { tools: [...new Set([...b.holes, ...b.slots].map(h => h.d))].map(d => [d, o.drill!.tool(d)]), depth: o.drill.depth } : null;
  const r = pcbNow<{ descs: Desc[]; skipped: number }>(["build", b, { at: o.at, mirror: o.mirror, iso: o.iso, drill, outline: o.outline }]);
  return r && Array.isArray(r.descs) && Number.isInteger(r.skipped) ? r : null;
}
