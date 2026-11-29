/**
 * NEU EINLESEN ANWENDEN GEGEN RUST PRÜFEN (src-tauri/src/reimportapply.rs)
 *
 * applyPlan bekommt einen Kennungs-Erzeuger, der sich jede neue Kennung merkt; Rust führt denselben Plan mit denselben
 * Kennungen aus, das Fenster vergleicht Listen, geänderte Listen, gewählte Formen und Zählungen. Übernommen wird das
 * Ergebnis des Fensters. Sehr große Zeichnungen (über 20 000 Formen) werden nicht verglichen.
 */
import { checkImport, importInApp } from "./importers/importRust.ts";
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

/** applyPlan wie bisher, dazu der Vergleich mit Rust (wartet nicht) */
export function applyChecked(lists: any[][], plan: Plan, ch: Choices, source: string): ApplyResult {
  const { r, ids } = applyWithIds(lists, plan, ch, source);
  if (importInApp() && lists.reduce((n, l) => n + l.length, 0) + plan.fresh.length <= 20000) {
    try {
      checkImport("reimport_apply_check", { job: { lists: copy(lists), plan: copy(plan), choices: choicesForRust(ch), source, ids } }, copy(r));
    } catch { /* nicht als JSON darstellbar */ }
  }
  return r;
}
