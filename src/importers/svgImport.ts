/**
 * SVG-IMPORT (Inkscape, Illustrator, CorelDRAW, Affinity, Fusion-Export ...)
 *
 * Gelesen wird in Rust (src-wasm/svgdoc.rs, Befehl svg_doc): die Datei als XML, Einheiten über width/height/viewBox,
 * Gruppen, <use>, Transformationen, path/rect/circle/ellipse/line/polyline/polygon, Ebenen (Inkscape). Ausgeblendete
 * Elemente und <defs>/<clipPath>/<mask> werden übersprungen. Hier werden nur noch die Meldungen zusammengesetzt.
 *
 * Texte in SVG werden NICHT übernommen (dafür "Objekt in Pfad umwandeln" im Grafikprogramm).
 */
import { emptyResult, type ImportResult, type Pt } from "./common.ts";
import { rustNowBin, rustOnly } from "../wasm/rustNow.ts";
import { subsOk } from "./svgSubs.ts";

type Tr = (k: string, p?: Record<string, string | number>) => string;
type Head = { err?: string; paths: [number, boolean, string | null, string | null][]; circles: [string | null, string | null][];
  skippedPath: number; skippedText: number; skippedImage: number; w: number | string | null; h: number | string | null };

export function parseSvg(text: string): ImportResult {
  const r = rustNowBin("svg_doc", new TextEncoder().encode(text));
  if (!r) throw new Error("svg_doc: Rust (WebAssembly) is not loaded");
  return svgResult(r.head, r.body, tr);
}
// i18n erst beim Aufruf laden (die Tests laufen ohne die Sprachdateien)
let tr: Tr = k => k;
void import("../i18n/i18n.ts").then(m => { tr = m.t as Tr; }).catch(() => {});

/** Antwort von svg_doc in ein ImportResult mit Meldungen (getrennt für den Test) */
export function svgResult(h: Head, body: ArrayBuffer, t: Tr): ImportResult {
  if (h.err === "tooBig") throw new Error(t("svg.errTooBig"));
  if (h.err) throw new Error(t("svg.errInvalid"));
  const f = new Float64Array(body), res = emptyResult();
  const origin = (key: string | null, layer: string | null) => ({ ...(key !== null ? { keys: [key] } : {}), ...(layer !== null ? { layer } : {}) });
  let k = 0;
  for (const [n, closed, key, layer] of h.paths) {
    const pts: Pt[] = [];
    for (let i = 0; i < n; i++, k += 2) pts.push({ x: f[k], y: f[k + 1] });
    res.paths.push({ pts, closed, ...origin(key, layer) });
  }
  for (const [key, layer] of h.circles) { res.circles.push({ cx: f[k], cy: f[k + 1], r: f[k + 2], ...origin(key, layer) }); k += 3; }
  if (h.skippedPath) res.warnings.push(t("svg.pathSkipped", { n: h.skippedPath }));
  if (h.skippedText) res.warnings.push(t("svg.textSkipped", { n: h.skippedText }));
  if (h.skippedImage) res.warnings.push(t("svg.imageSkipped", { n: h.skippedImage }));
  const wMm = h.w === null ? null : Number(h.w), hMm = h.h === null ? null : Number(h.h);
  res.info = t("svg.info", { paths: res.paths.length, circles: res.circles.length }) + (wMm ? ", " + t("svg.doc", { w: wMm.toFixed(1), h: (hMm ?? 0).toFixed(1) }) : ", " + t("svg.px"));
  return res;
}

type SvgSub = { pts: Pt[]; closed: boolean };
/** Pfad-Daten ("d") in Teilpfade – nur in Rust (importsvg.rs, import_svg als WebAssembly); ohne brauchbare Antwort ein Fehler */
export function parsePathData(d: string, tol: number): SvgSub[] {
  return rustOnly<SvgSub[]>("import_svg", { paths: [[d, tol]], transforms: [] }, "svg path",
    (r: any) => (Array.isArray(r?.paths) && r.paths.length === 1 ? r.paths[0] : null), subsOk);
}
