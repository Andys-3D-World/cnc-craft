/**
 * PERFORATION und VERTEILEN AUF EINER STRECKE – gerechnet nur in Rust (src-tauri/src/pathops.rs, sofort als WebAssembly).
 */
import { path, pathOpNow } from "./pathOpsRust.ts";

export interface Pp { x: number; y: number }

/** Strecke in Schnitt und Lücke zerlegen. Geschlossene Pfade: der Abstand wird angeglichen, damit das Muster aufgeht */
export const perforate = (pts: Pp[], closed: boolean, cut: number, gap: number): Pp[][] =>
  pathOpNow({ op: "perforate", list: [path({ pts, closed })], cut, gap });

export interface PathSpot { x: number; y: number; angle: number }

/** Gleichmäßig verteilte Stellen auf einer Strecke, mit Richtung. Offen: von Anfang bis Ende, geschlossen: rundum */
export const spotsOnPath = (pts: Pp[], closed: boolean, count: number): PathSpot[] =>
  pathOpNow({ op: "spots", path: path({ pts, closed }), count });
