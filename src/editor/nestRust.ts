/**
 * VERSCHACHTELN IN RUST (src-tauri/src/nest.rs)
 *
 * Die Raster der Teile zeichnet nur das Fenster (Canvas – das lässt sich nicht pixelgenau nachbauen). Die Platzsuche
 * darauf rechnet nur Rust: Hindernisse und verbrauchte Fläche eintragen, jedes Teil (größtes zuerst) an die unterste,
 * dann linkeste freie Stelle, die beste Drehung, danach mittig schieben. In der App über die Brücke (bis zu einer Größe),
 * sonst und in der Vorschau im Browser in der WebAssembly-Datei (nest.ts, nestNow).
 */
import { importInApp, readInRust } from "../importers/importRust";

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

/** Auftrag für nest_check: der Datensatz ohne ein altes Ergebnis, als reines JSON */
export function nestJob(rec: NestRecord): unknown {
  const job = { ...rec };
  delete job.result;
  return JSON.parse(JSON.stringify(job));
}

/** In der App über die Brücke (wartet nicht); null = Vorschau im Browser, zu groß oder gescheitert – dann rechnet die WebAssembly-Datei */
export async function nestInRust(rec: NestRecord): Promise<NestAnswer | null> {
  if (!importInApp() || tooBig(rec)) return null;
  return readInRust<NestAnswer | null>("nest_check", { job: nestJob(rec) }, () => null, { usable: r => !!r && Array.isArray(r.placed) });
}
