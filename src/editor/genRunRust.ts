/**
 * GENERATOR NOCHMAL BEARBEITEN – NUR RUST (src-tauri/src/genrun.rs, im Fenster als WebAssembly)
 *
 * Kennzeichnen beim Einfügen (tagNow), Prüfen beim Öffnen zum Bearbeiten (checkRunNow) und beim OK Einstellungen
 * übertragen, ersetzen und neu kennzeichnen (editNow) rechnet Rust; die Kennung des Laufs gibt das Fenster mit.
 * Beim Ersetzen gehen nur die alten Formen ganz hin, von allen anderen nur die Kennung (Bilddaten bleiben im Fenster);
 * zurück bleiben dieselben Objekte, nur in Rusts Reihenfolge, die neuen mit Rusts Feldern.
 */
import { rustNow, rustOnly } from "../wasm/rustNow.ts";
import { plainData } from "../reimportApplyRust.ts";
import { takeOver } from "../takeOver.ts";
import { newId } from "../shapeTransform.ts";

/** Lauf kennzeichnen: Rust schreibt die Kennzeichen in made (an Ort und Stelle übernommen). null = nicht gekennzeichnet */
export function tagNow(made: any[], type: string, settings: unknown): string | null {
  if (!made.every(plainData) || !plainData(settings)) return null;
  const id = newId();
  const r = rustNow<any>("gen_run_check", { job: { op: "tag", made, type, settings, id } });
  if (r && !r.error && (r.id === null || r.id === id) && takeOver(made, r.made)) return r.id;
  console.warn("gen_run_check tag: no usable answer from Rust (WebAssembly) – the run is not marked");
  return null;
}

/** Lauf prüfen (was wurde von Hand geändert, um welchen Winkel gedreht) – nur Rust; der Winkel dreht beim Ersetzen die neuen Teile */
export function checkRunNow<T>(parts: any[]): T {
  return rustOnly("gen_run_check", { job: { op: "check", parts } }, "genRunCheck");
}

/**
 * OK beim Bearbeiten: Einstellungen der alten Teile auf die neuen übertragen, den Lauf in der Liste ersetzen (gedreht um
 * angle, an die Stelle der alten) und neu kennzeichnen (settings null = nicht; roles fehlt = Rust bestimmt sie). Antwort: die neue Liste (dieselben
 * Objekte) und die Kennung; null = keine brauchbare Antwort (dann bleibt alles, wie es ist)
 */
export function editNow(old: any[], made: any[], all: any[], angle: number, type: string, settings: unknown, roles?: unknown[]):
  { list: any[]; id: string | null } | null {
  const oldIds = new Set(old.map(s => s.id));
  const id = newId();
  const job = { op: "edit", old, made, all: all.map(s => (oldIds.has(s.id) ? s : { id: s.id })), angle: Number(angle) || 0, type,
    settings: settings ?? null, roles, id };
  const r = rustNow<any>("gen_run_check", { job });
  if (!r || r.error || !Array.isArray(r.list) || !(r.id === null || r.id === id)) return null;
  const byId = new Map<unknown, any>(all.map(s => [s.id, s]));
  const madeIds = new Set(made.map(s => s.id));
  const list = r.list.map((x: any) => (madeIds.has(x?.id) ? made.find(m => m.id === x.id) : byId.get(x?.id)));
  if (list.some((x: any) => !x) || !takeOver(made, r.made)) return null;
  return { list, id: r.id };
}
