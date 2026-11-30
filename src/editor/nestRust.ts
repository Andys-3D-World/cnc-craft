/**
 * VERSCHACHTELN IN RUST, MIT DEM TYPESCRIPT GEPRÜFT (src-tauri/src/nest.rs)
 *
 * Die Raster der Teile zeichnet nur das Fenster (Canvas – das lässt sich nicht pixelgenau nachbauen). Die Platzsuche
 * darauf ist reine Rechnung: Hindernisse und verbrauchte Fläche eintragen, jedes Teil (größtes zuerst) an die unterste,
 * dann linkeste freie Stelle, die beste Drehung, danach mittig schieben. Rust sucht mit denselben Rastern noch einmal,
 * das Fenster vergleicht Reihenfolge, Plätze, Drehungen und Verschiebungen. Benutzt wird das Ergebnis des Fensters.
 * Nur bis zu einer Größe (sonst wäre schon das Mitschicken teuer). Vorschau im Browser und Tests: nichts wird geprüft.
 */
import { checkImport, importInApp, readInRust } from "../importers/importRust";

export interface NestRecord {
  /** die Formen, aus denen die Teile gebildet werden (je Satz eine Liste, ohne Bilddaten) */
  sets: any[][];
  cols: number; rows: number; lo: number; hiX: number; hiY: number; cell: number;
  tr: boolean; mx: boolean; my: boolean; cx: boolean; cy: boolean;
  /** Raster je Maske (gleiche Teile teilen sich eine Maske und damit die letzte Fundstelle) */
  masks: { cols: number; rows: number; runs: [number, number][][]; cells: number }[];
  /** Hindernisse: Maske an (x, y), eingetragen auch eine Zelle weiter rechts/oben */
  obstacles: { mask: number; x: number; y: number }[];
  /** verbrauchte Fläche der Platte bzw. außerhalb der eigenen Kontur: belegte Zellen [Anfang, Länge], dann um grow dicker */
  stock: { cells: [number, number][]; grow: number } | null;
  outline: { cells: [number, number][]; grow: number } | null;
  /** Teile in der Reihenfolge vor dem Sortieren: Größe und je Drehung die Maske mit ihrer Lage */
  units: { size: number; masks: { a: number; mask: number; ox: number; oy: number }[] }[];
  result?: unknown;
}

const MAX_ENTRIES = 300_000;

/** Antwort von nest_check (wie result im Fenster): je Teil (Nummer vor dem Sortieren) gelegt?, Drehung, Verschiebung; mittig geschoben? */
export interface NestAnswer {
  placed: { unit: number; placed: boolean; a?: number; x?: number; y?: number; dx?: number; dy?: number }[];
  centre: { sx: number; sy: number; moved: boolean; dx?: number; dy?: number } | null;
}

/** zu groß für den Weg zu Rust (Raster und Formen als JSON)? */
function tooBig(rec: NestRecord): boolean {
  let n = rec.cols * rec.rows > 2_000_000 ? Infinity : 0;
  for (const m of rec.masks) for (const r of m.runs) n += r.length + 1;
  n += (rec.stock?.cells.length ?? 0) + (rec.outline?.cells.length ?? 0);
  for (const l of rec.sets) for (const s of l) n += Array.isArray(s.points) ? s.points.length : 1;
  return n > MAX_ENTRIES;
}

/** In der App: Rust sucht die Plätze (nest.rs); null = ohne Rust, zu groß oder gescheitert – dann sucht das Fenster */
export async function nestInRust(rec: NestRecord): Promise<NestAnswer | null> {
  if (!importInApp() || tooBig(rec)) return null;
  const job = { ...rec };
  delete job.result;
  return readInRust<NestAnswer | null>("nest_check", { job: JSON.parse(JSON.stringify(job)) }, () => null, { usable: r => !!r && Array.isArray(r.placed) });
}

/** Platzsuche des Fensters mit Rust vergleichen (wartet nicht) */
export function checkNest(rec: NestRecord, result: unknown) {
  if (!importInApp()) return;
  let n = rec.cols * rec.rows > 2_000_000 ? Infinity : 0;
  for (const m of rec.masks) for (const r of m.runs) n += r.length + 1;
  n += (rec.stock?.cells.length ?? 0) + (rec.outline?.cells.length ?? 0);
  for (const l of rec.sets) for (const s of l) n += Array.isArray(s.points) ? s.points.length : 1;
  if (n > MAX_ENTRIES) return;
  const job = { ...rec };
  delete job.result;
  checkImport("nest_check", { job: JSON.parse(JSON.stringify(job)) }, JSON.parse(JSON.stringify(result)));
}
