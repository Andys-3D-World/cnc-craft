/**
 * NEU EINLESEN ANWENDEN IN RUST (src-tauri/src/reimportapply.rs)
 *
 * Den Plan führt nur Rust aus (applyInRust, als WebAssembly): es bekommt einen Vorrat frischer Kennungen und nimmt sie
 * der Reihe nach. Lange Texte (Bilddaten) gehen wie bei den verknüpften Kopien nur als Platzhalter hin und zurück.
 * Ohne brauchbare Antwort gibt es einen Fehler – das Fenster rechnet nicht selbst.
 * applyWithIds (TypeScript-Fassung) braucht nur noch der Zwillings-Test.
 */
import { rustOnly } from "./wasm/rustNow.ts";
import { Holder } from "./editor/linkRust.ts";
import { applyPlan, type ApplyResult, type Choices } from "./reimportApply.ts";
import type { Plan } from "./reimportMatch.ts";
import { newId } from "./shapeTransform.ts";


/** Auswahl wie `reimportapply::Choices` (Mengen als Listen) */
export const choicesForRust = (ch: Choices) =>
  ({ changed: ch.changed, added: ch.added, gone: ch.gone, skip: [...ch.skip], off: [...ch.off], unclear: [...ch.unclear.entries()], openNew: ch.openNew });

/** applyPlan mit gemerkten Kennungen; ids = die Reihe der Kennungen, die es benutzt hat */
export function applyWithIds(lists: any[][], plan: Plan, ch: Choices, source: string, makeId: () => string = newId): { r: ApplyResult; ids: string[] } {
  const ids: string[] = [];
  const r = applyPlan(lists, plan, ch, source, () => { const v = makeId(); ids.push(v); return v; });
  return { r, ids };
}

/** nur einfache Daten (Zahlen, Texte, Listen, einfache Objekte): dann ist Rusts JSON-Antwort dasselbe wie die Formen */
export function plainData(v: unknown): boolean {
  if (v === null || typeof v !== "object") return typeof v !== "function" && typeof v !== "bigint" && typeof v !== "symbol" && (typeof v !== "number" || Number.isFinite(v));
  if (Array.isArray(v)) return v.every(plainData);
  const proto = Object.getPrototypeOf(v);
  return (proto === Object.prototype || proto === null) && Object.values(v).every(x => x === undefined || plainData(x));
}

/** genug Kennungen für alles, was Rust neu anlegen kann (Formen, Gruppen, Herkunft, verknüpfte Kopien) */
export const idPool = (lists: any[][], plan: Plan, make: () => string = newId) =>
  Array.from({ length: 4 * (plan.fresh.length + lists.reduce((n, l) => n + l.length, 0)) + 64 }, make);

/** passt Rusts Antwort (gleich viele Listen, Vorrat hat gereicht – sonst steht „?“ als Kennung darin)? */
export function applyUsable(r: ApplyResult, lists: any[][]): boolean {
  if (!r || !Array.isArray(r.lists) || r.lists.length !== lists.length || !Array.isArray(r.changed) || r.changed.length !== lists.length) return false;
  if (!Array.isArray(r.touched) || !r.done || ![r.done.changed, r.done.added, r.done.removed, r.done.copies].every(Number.isFinite)) return false;
  return !r.touched.includes("?") && r.lists.every(l => Array.isArray(l) && l.every(s => s && s.id !== "?"));
}

/** Plan ausführen – nur in Rust (siehe oben); ohne brauchbare Antwort ein Fehler */
export function applyInRust(lists: any[][], plan: Plan, ch: Choices, source: string, makeId: () => string = newId): ApplyResult {
  const h = new Holder();
  const job = { lists: h.pack(lists), plan: h.pack(plan), choices: choicesForRust(ch), source: h.pack(source), ids: idPool(lists, plan, makeId) };
  const r = rustOnly<ApplyResult>("reimport_apply_check", { job }, "reimportApply", (x: unknown) => x, (x: any) => applyUsable(x, lists));
  return { ...r, lists: h.unpack(r.lists) };
}
