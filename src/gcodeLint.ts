/**
 * G-CODE-PRÜFER (ohne Oberfläche): liest fertigen G-Code und meldet, was an der Maschine gefährlich oder falsch wäre.
 * Kennt nur den Text, nichts vom Programm. Es wird G90 erwartet. Zoll (G20) wird in mm umgerechnet und genauso geprüft
 * (Dateien für LinuxCNC/Mach aus dem Post-Prozessor); die Grenzen (Bett, Oberfläche) bleiben in mm.
 *
 * Prüft: kaputte Zahlen, zu lange Zeilen, Kommentare, Vorschub, Werkzeug an/aus, Eilfahrten im Material
 * und bei eingeschaltetem Laser/Brenner, Bereich des Betts, Ende des Programms.
 *
 * LASER, „cut-power-zero“ (Schneiden mit Leistung 0, z. B. Ebene auf 0 %): Bildgravur fährt mit Absicht mit S0 –
 * vor und nach jeder Zeile über den Rand hinaus und über weiße Stellen in der Zeile. Unterschieden wird am Zug:
 * alle G1-Fahrten in X/Y zwischen zwei Unterbrechungen (Eilfahrt, M-Befehl, Bogen, Z, G91 …). Ein Zug ist eine
 * Gravurzeile, wenn er EINE gerade Strecke in EINER Richtung ist und darin auch mit Leistung gefahren wird; dann
 * sind seine S0-Stücke gewollt. In jedem anderen Zug wird jede S0-Fahrt gemeldet: eine Kontur mit 0 % hat nirgends
 * Leistung, und eine Kontur mit einem S0-Stück ist keine Gerade. Es gibt keine Markierung im G-Code, die die Regel
 * abschaltet – nur die Form zählt, also auch bei G-Code aus anderen Programmen.
 */
import { rustNow, rustOnly } from "./wasm/rustNow.ts";
export type LintKind = "mill" | "laser" | "plasma" | "lathe";
/** Which rules fit the machine type (plotter: like the lathe rules) – decided only in Rust (gcodelint.rs, lint_kind_of).
 *  Without an answer an error: a wrong kind would leave out checks, so the job is not handed over. */
export function lintKindOf(mode: "mill" | "laser" | "plasma" | "lathe" | "plotter"): LintKind {
  return rustOnly<LintKind>("gcode_lint_kind", { mode }, "lintKindOf", r => r, x => typeof x === "string");
}
export interface LintOptions { kind: LintKind; bedW?: number; bedH?: number; sMax?: number; maxLine?: number }
export interface LintIssue { rule: string; line: number; text: string }

export function lintGcode(code: string, o: LintOptions): LintIssue[] {
  // nur Rust (gcodelint.rs, sofort als WebAssembly) – ohne Antwort ein Fehler, der Start wird dann nicht freigegeben
  const r = rustNow<LintIssue[]>("gcode_lint_check", { job: { code, o: { ...o } } });
  if (!Array.isArray(r)) throw new Error("gcode_lint_check: Rust (WebAssembly) is not available");
  return r;
}

/** Häufigkeit je Regel – für Übersichten */
export function lintSummary(list: LintIssue[]): Record<string, number> {
  const r: Record<string, number> = {};
  for (const i of list) r[i.rule] = (r[i.rule] || 0) + 1;
  return r;
}
