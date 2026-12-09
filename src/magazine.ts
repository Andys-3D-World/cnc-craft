/**
 * WERKZEUGMAGAZIN – Angaben und Aufrufe; gerechnet wird nur in Rust (magazine.rs; Tests in tests/magazine.test.ts)
 *
 * Plätze mit Nummer und Werkzeug. Zwei Arten:
 *   hand  nur die Nummer: beim Wechsel steht im Fenster, aus welchem Platz das Werkzeug kommt
 *   rack  feste Werkzeugreihe auf der Maschine + Spindel mit geschaltetem Spanner: CNC Craft legt ab und holt selbst
 *
 * Sicherheit der Reihe (rack):
 *  - Z fährt nur über einem Platz nach unten und nie tiefer als dessen eingetragene Höhe, die letzten mm langsam
 *  - quer gefahren wird nur auf der freien Höhe (zClear); nur die Gabel-Einfahrt liegt tiefer
 *  - der Spanner wird nur mit M64/M65 (Ausgang P…) geschaltet. M3/M4 (Spindel) und M7/M8 (Kühlung) sind verboten:
 *    die kommen auch in Programmen vor, dann ginge der Spanner bei laufender Spindel auf
 *  - jeder Platz wird zuerst Schritt für Schritt geprüft; jede Änderung an den Werten verlangt das neu
 */
import { rustNow, rustOnly } from "./wasm/rustNow.ts";
export type MagKind = "off" | "hand" | "rack";
export type Entry = "top" | "fork";
export type Dir = "x+" | "x-" | "y+" | "y-";
export interface XYZ { x: number; y: number; z: number }

export interface Slot {
  n: number;           // Platznummer (1 …)
  toolId: string;      // "" = leer
  x: number; y: number; z: number; // Maschinen-Koordinaten: hier sitzt das Werkzeug im Platz (Spindel gespannt)
  set: boolean;        // Stelle eingetragen
  okGet: boolean;      // Schritt für Schritt geholt
  okPut: boolean;      // Schritt für Schritt abgelegt
}
export interface Magazine {
  kind: MagKind;
  entry: Entry;
  dir: Dir;            // Gabel: in diese Richtung ist der Platz offen (dort steht die Spindel vor dem Einfahren)
  slide: number;       // Gabel: Weg der Einfahrt (mm)
  approach: number;    // die letzten mm nach unten langsam
  zClear: number;      // Maschinen-Z, auf der quer gefahren wird
  feedXY: number; feedZ: number; slow: number; // mm/min
  open: string; close: string;     // M64 P0 / M65 P0
  openS: number;       // Wartezeit nach Spanner auf/zu (s)
  spinS: number;       // Wartezeit nach Spindel aus (s)
  always: boolean;     // auch bei geprüften Plätzen jeden Schritt bestätigen
  auto: boolean;       // nach dem Wechsel ohne Klick weiter (nur wenn beide Plätze geprüft sind)
  size: number;        // Breite eines Platzes (mm), für Anzeige und Sperrzone
  top: number;         // Oberkante der Reihe mit Werkzeugen über der Material-Oberseite (mm), für die Sperrzone
  slots: Slot[];
  inSpindle: number;   // Platznummer des Werkzeugs in der Spindel, 0 = leer, -1 = unbekannt
}

export const MAX_SLOTS = 24;

/** eine Frage an Rust (magazine.rs, magazine_parts als WebAssembly); null = „nichts“ oder keine Antwort */
const ask = <T>(args: Record<string, unknown>): T | null => rustNow<T>("magazine_parts", args);

/** Nur Schaltbefehle für freie Ausgänge, sonst "" */
export function cleanOutput(v: any): string {
  const r = ask<string>({ op: "cleanOutput", v: typeof v === "string" ? v : null });
  return typeof r === "string" ? r : "";
}

export function cleanMagazine(raw: any): Magazine {
  // nur Rust (magazine.rs, als WebAssembly)
  let plain: unknown = null;
  try { plain = JSON.parse(JSON.stringify(raw ?? null)); } catch { plain = null; }
  return rustOnly<Magazine>("magazine_clean", { raw: plain }, "cleanMagazine", (x: unknown) => x, (x: any) => !!x && typeof x === "object" && Array.isArray(x.slots));
}

/** Platz mit dieser Nummer (null = gibt es nicht; ohne Antwort aus Rust auch – dann wechselt nichts von selbst) */
export function slotOf(m: Magazine, n: number): Slot | null { return ask<Slot>({ op: "slotOf", m, n }); }
/** Platz eines Werkzeugs (null = liegt nicht im Magazin oder keine Antwort: dann wechselt der Mensch von Hand) */
export function slotForTool(m: Magazine, toolId: string): Slot | null {
  return toolId ? ask<Slot>({ op: "forTool", m, id: toolId }) : null;
}

type BoxXY = { x0: number; y0: number; x1: number; y1: number };
/** Rechteck um die ganze Reihe in der Zeichnung (null = noch kein Platz eingetragen). Bei der Gabel mit der Einfahrt */
export function rackBox(m: Magazine, zero: { x: number; y: number }, withSlide = false): BoxXY | null {
  return ask<BoxXY>({ op: "box", m, zero: { x: zero.x, y: zero.y }, slide: withSlide });
}
/**
 * Alles für das Bild der Reihe in einer Frage (Maschinen-Koordinaten minus Nullpunkt der Zeichnung): Rahmen, bei der Gabel
 * der Rahmen mit Einfahrt, und je eingetragenem Platz (in der Reihenfolge von m.slots) Mitte und Anfang der Einfahrt
 */
export function rackLook(m: Magazine, zero: { x: number; y: number }): { box: BoxXY; wide: BoxXY | null; slots: { n: number; x: number; y: number; arrow: number[] | null }[] } | null {
  return ask({ op: "look", m, zero: { x: zero.x, y: zero.y } });
}

export type MagProblem = "outputs" | "same" | "noSlot" | "unset" | "clear" | "near" | "double" | "";

/**
 * Ein Schritt des Wechsels. down = fährt nach unten oder quer in den Platz und darf das nur genau dort
 * (at = wo die Maschine dafür stehen muss)
 */
export type Step =
  | { k: "up"; z: number }
  | { k: "xy"; x: number; y: number; feed: number; at?: XYZ }
  | { k: "z"; z: number; feed: number; at: { x: number; y: number } }
  | { k: "out"; cmd: string; what: "open" | "close"; wait: number };

/** Muss dieser Vorgang Schritt für Schritt bestätigt werden? Ohne Antwort aus Rust: ja */
export function needsSteps(m: Magazine, s: Slot, what: "get" | "put"): boolean { return ask<boolean>({ op: "needs", m, slot: s, what }) !== false; }

/** Darf ein Wechsel ohne Klick weiterlaufen? Nur auf Wunsch, und nur wenn beide Plätze schon geprüft sind. Ohne Antwort: nein */
export function runsOn(m: Magazine, want: Slot): boolean { return ask<boolean>({ op: "runs", m, slot: want }) === true; }

export type RackBlock = "grbl" | "firmware" | "home" | "inch" | "sensor" | "spindle" | "noRust" | MagProblem;

type Why<T> = { why: T; n: number };
const whyOk = (x: any) => !!x && typeof x.why === "string" && Number.isFinite(x.n);
/**
 * Regeln des Magazins – nur Rust (magazine.rs, magazine_rules als WebAssembly): stimmt die Einrichtung, darf die Reihe
 * gerade fahren. Ohne brauchbare Antwort: gesperrt („noRust“), damit nichts fährt
 */
export function rackRules(m: Magazine, env: { grbl: boolean; firmware: string; homed: boolean; inches: boolean; sensor: boolean }): { problem: Why<MagProblem>; blocked: Why<RackBlock> } {
  const r = rustNow<{ problem: Why<MagProblem>; blocked: Why<RackBlock> }>("magazine_rules", JSON.parse(JSON.stringify({ m, env })));
  if (r && whyOk(r.problem) && whyOk(r.blocked)) return r;
  return { problem: { why: "", n: 0 }, blocked: { why: "noRust", n: 0 } };
}
