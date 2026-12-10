/**
 * LASER-EBENEN, PLASMA-SCHNITTE, WERKZEUGE, FRÄS-PROFILE: gespeicherte Listen prüft nur Rust (layercuts.rs, cutdata.rs –
 * im Fenster als WebAssembly). Eine leere Kennung schreibt Rust als "x?"; die neue Kennung vergibt das Fenster.
 */
import { rustOnly } from "./wasm/rustNow.ts";

/** Liste nur in Rust prüfen (cmd + Auftrag); "x?" = leere Kennung → eine neue aus der Uhrzeit, wie früher im Fenster */
export function cleanListInRust<T extends { id: string }>(cmd: "layer_cuts_check" | "cut_data_check", job: Record<string, unknown>, label: string): T[] {
  let plain: unknown;
  try { plain = JSON.parse(JSON.stringify(job)); } catch { return []; }
  const list = rustOnly<T[]>(cmd, { job: plain }, label, (r: unknown) => r, Array.isArray);
  return list.map(e => (e.id === "x?" ? { ...e, id: "x" + Date.now().toString(36) } : e));
}


/**
 * Auftrag an die Listen in Rust (layercuts.rs, cutdata.rs); ohne Antwort ein Fehler. NaN und Infinity gehen als Text
 * hinüber: JSON machte daraus null, und null zählt als 0 – ein kaputter Wert würde dann übernommen.
 */
export function listRust<T>(cmd: "layer_cuts_check" | "cut_data_check", job: Record<string, unknown>, label: string): T {
  const plain = JSON.parse(JSON.stringify(job, (_k, v) => (typeof v === "number" && !Number.isFinite(v) ? String(v) : v)));
  return rustOnly<T>(cmd, { job: plain }, label, (r: unknown) => r, (x: unknown) => !!x && typeof x === "object");
}

/** Übernehmen aus Projekt/Sicherung: je neuem Eintrag die Stelle in own mit denselben Werten, sonst -1 (hängt dann hinten an own) */
export function sameInRust(kind: "laser" | "plasma" | "tools" | "profiles", own: unknown[], inc: unknown[]): number[] {
  return inc.length ? listRust<number[]>("layer_cuts_check", { op: "same", kind, own, inc }, "same entries") : [];
}

/** Ergebnis für den Vergleich: eine leere Kennung bekommt im Fenster eine aus der Uhrzeit – Rust schreibt dafür "x?" */
export function listForRust<T extends { id: string }>(raw: unknown, list: T[]): T[] {
  const kept = Array.isArray(raw) ? raw.filter((x: any) => x && typeof x.id === "string") : [];
  return list.map((e, i) => (String((kept[i] as any)?.id).replace(/[^A-Za-z0-9_.-]/g, "_").slice(0, 64) ? e : { ...e, id: "x?" }));
}

