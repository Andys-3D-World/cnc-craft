/**
 * NEU EINLESEN ANWENDEN IN RUST (src-tauri/src/reimportapply.rs)
 *
 * In der App führt Rust den Plan aus (applyInRust): es bekommt einen Vorrat frischer Kennungen und nimmt sie der Reihe nach.
 * Übernommen wird sein Ergebnis, wenn die Formen nur einfache Daten tragen und der Vorrat gereicht hat; sonst und ohne Rust
 * führt das Fenster den Plan aus. Sehr große Zeichnungen (über 20 000 Formen) rechnet immer das Fenster.
 * applyWithIds merkt sich die Kennungen, die das Fenster benutzt hat (für den Zwillings-Test).
 */
import { importInApp, readInRust } from "./importers/importRust.ts";
import { applyPlan, type ApplyResult, type Choices } from "./reimportApply.ts";
import type { Plan } from "./reimportMatch.ts";
import { newId } from "./shapeTransform.ts";

const copy = (v: unknown) => JSON.parse(JSON.stringify(v ?? null));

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

/** Plan ausführen: in der App Rust, sonst das Fenster (siehe oben) */
export async function applyInRust(lists: any[][], plan: Plan, ch: Choices, source: string): Promise<ApplyResult> {
  const ts = () => applyPlan(lists, plan, ch, source);
  if (!importInApp() || lists.reduce((n, l) => n + l.length, 0) + plan.fresh.length > 20000) return ts();
  if (!lists.every(l => l.every(plainData)) || !plainData(plan)) return ts();
  const job = { lists: copy(lists), plan: copy(plan), choices: choicesForRust(ch), source, ids: idPool(lists, plan) };
  return readInRust<ApplyResult>("reimport_apply_check", { job }, ts, { usable: r => applyUsable(r, lists) });
}
