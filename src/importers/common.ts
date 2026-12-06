/**
 * GEMEINSAME HELFER FÜR ALLE DATEI-IMPORTE
 *
 * Alle Importer liefern ihr Ergebnis in Millimetern mit Y nach OBEN
 * (wie an der Maschine). Kurven werden (in Rust) in kurze Geraden zerlegt,
 * Kreise bleiben als echte Kreise erhalten (werden dann mit G2 gefräst).
 */
import { rustNowBin } from "../wasm/rustNow.ts";

export interface Pt { x: number; y: number; }
/** Herkunft in der Datei (DXF-Handle bzw. SVG-id, Ebene) – nur für „Zeichnung neu einlesen“ (reimportMatch.ts), fremder Text */
export interface ImpOrigin { keys?: string[]; layer?: string; }
export interface ImpPath extends ImpOrigin { pts: Pt[]; closed: boolean; }
export interface ImpCircle extends ImpOrigin { cx: number; cy: number; r: number; }
export interface ImpText extends ImpOrigin { text: string; x: number; y: number; height: number; rotation: number; font?: string; }

export interface ImportResult {
  paths: ImpPath[];
  circles: ImpCircle[];
  texts: ImpText[];
  warnings: string[];
  info: string;
}

export function emptyResult(): ImportResult {
  return { paths: [], circles: [], texts: [], warnings: [], info: "" };
}

// Matrizen und das Zerlegen von Kurven rechnen die Importer in Rust (importsvg.rs, importplt.rs, svgdoc.rs …).

/**
 * Offene Linien zu Konturen verbinden – nur in Rust (src-wasm/importjoin.rs, Befehl import_join); ohne Antwort ein Fehler.
 * Kennungen/Ebenen sind fremder Text aus der Datei: sie gehen nur hin und zurück. Ohne gültige Toleranz bleibt alles, wie es ist.
 */
export function joinPaths(paths: ImpPath[], tol: number): ImpPath[] {
  if (!Number.isFinite(tol)) return paths;
  const r = joinPathsRust(paths, tol);
  if (!r) throw new Error("import_join: no answer from Rust (WebAssembly)");
  return r;
}

function joinPathsRust(paths: ImpPath[], tol: number): ImpPath[] | null {
  if (!Number.isFinite(tol)) return null;
  let n = 0;
  const head: { n: number; closed: boolean; keys?: string[]; layer?: string }[] = [];
  for (const p of paths) {
    if (!Array.isArray(p.pts) || (p.keys !== undefined && !(Array.isArray(p.keys) && p.keys.every(k => typeof k === "string")))
      || (p.layer !== undefined && typeof p.layer !== "string")) return null;
    head.push({ n: p.pts.length, closed: !!p.closed, ...(p.keys ? { keys: p.keys } : {}), ...(p.layer !== undefined ? { layer: p.layer } : {}) });
    n += p.pts.length;
  }
  const h = new TextEncoder().encode(JSON.stringify({ tol, paths: head }));
  const buf = new Uint8Array(4 + h.length + n * 16), dv = new DataView(buf.buffer);
  dv.setUint32(0, h.length, true);
  buf.set(h, 4);
  let o = 4 + h.length;
  for (const p of paths) for (const q of p.pts) { dv.setFloat64(o, q.x, true); dv.setFloat64(o + 8, q.y, true); o += 16; }
  const r = rustNowBin("import_join", buf);
  const list = r?.head?.paths;
  if (!r || !Array.isArray(list)) return null;
  const f = new Float64Array(r.body.slice(0));
  if (list.reduce((s: number, p: { n: number }) => s + p.n, 0) * 2 !== f.length) return null;
  let k = 0;
  return list.map((p: { n: number; closed: boolean; keys?: string[]; layer?: string }) => {
    const pts: Pt[] = [];
    for (let i = 0; i < p.n; i++, k += 2) pts.push({ x: f[k], y: f[k + 1] });
    return { pts, closed: p.closed, ...(p.keys ? { keys: p.keys } : {}), ...(p.layer !== undefined ? { layer: p.layer } : {}) };
  });
}

export function resultBounds(r: ImportResult) {
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  const add = (x: number, y: number) => {
    if (x < minX) minX = x; if (x > maxX) maxX = x;
    if (y < minY) minY = y; if (y > maxY) maxY = y;
  };
  for (const p of r.paths) for (const q of p.pts) add(q.x, q.y);
  for (const c of r.circles) { add(c.cx - c.r, c.cy - c.r); add(c.cx + c.r, c.cy + c.r); }
  if (minX === Infinity) return null;
  return { minX, minY, maxX, maxY };
}

/** Text-Datei dekodieren: erst UTF-8, bei Fehlern Windows-1252 (ältere DXF-Dateien) */
export function decodeText(bytes: Uint8Array): string {
  try { return new TextDecoder("utf-8", { fatal: true }).decode(bytes); }
  catch { return new TextDecoder("windows-1252").decode(bytes); }
}
