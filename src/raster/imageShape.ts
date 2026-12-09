/**
 * BILD ALS FORM (Bildgravur mit dem Laser)
 *
 * Form: { type: "image", points: [unten links, unten rechts, oben rechts, oben links] (Welt-Pixel),
 *         img: { src (Daten-URL), pw, ph, preset, raster, adjust, interval, minPower, overscan } }
 * Die vier Ecken machen Verschieben, Skalieren, Drehen und Spiegeln wie bei einer Polylinie möglich –
 * Bildpunkt (u, v) liegt bei p0 + u·(p1 − p0) + v·(p3 − p0).
 *
 * Gerastert wird mit 1 Bildpunkt = Linienabstand (z. B. 0,1 mm = 254 DPI). Das Ergebnis wird je Form
 * zwischengespeichert und neu gerechnet, wenn sich Größe oder Einstellungen ändern.
 */
import { Pt, newId, updatePolylineBounds } from "../shapeTransform";
import { t } from "../i18n/i18n";
import { maskBurn } from "./burnImage";
import { rustNow } from "../wasm/rustNow";
import { Adjust, NO_ADJUST, RasterSettings, EngravePreset, presetSettings, toGray, autoAdjust, burnPixels } from "./dither";
import { rasterInRust, rasterJob, rasterNow, rustRasterOn } from "./rasterRust";

export interface ImageSettings {
  src: string;          // Bild als Daten-URL (verkleinert)
  pw: number; ph: number;
  preset: EngravePreset | "custom";
  raster: RasterSettings;
  adjust: Adjust;
  interval: number;     // Linienabstand in mm (= Größe eines Bildpunkts)
  minPower: number;     // % – nur Graustufen: so viel Leistung für fast weiße Stellen
  overscan: number;     // mm – über den Rand hinaus fahren, damit die Kanten gleichmäßig werden
  bg?: { on: boolean; tol: number };  // Hintergrund entfernen (Toleranz 0…100)
  /** Bildmaske: nur innerhalb dieser Konturen gravieren (Gerade/Ungerade). Punkte in Bild-Anteilen: u nach rechts, v nach oben */
  mask?: { u: number; v: number }[][];
}

// Große Bilder auf der Grafikkarte verbessern (fällt von selbst auf die CPU zurück)

/** Rechnung in Rust (src-wasm/imgextra.rs, img_geo); null = keine Antwort oder nichts da */
const geo = <T>(op: string, args: Record<string, unknown>) => rustNow<T>("img_geo", { op, ...args });

// ---------------------------------------------------------------------
// Anlegen
// ---------------------------------------------------------------------

/** Bild-Datei laden, verkleinern (max. 1600 px), als neue Bild-Form (Breite widthMm, unten links bei x0/y0 mm) */
export async function createImageShape(name: string, bytes: Uint8Array, widthMm: number, x0: number, y0: number, maxPx = 1600): Promise<any> {
  const ext = name.split(".").pop()?.toLowerCase() || "png";
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: imageMime(ext) }));
  try {
    const im = await loadImg(url, ext);
    // SVG hat keine feste Pixelgröße – immer auf 1600 px rechnen, damit Linien scharf bleiben
    const size = geo<{ pw: number; ph: number }>("load", { w: im.naturalWidth, h: im.naturalHeight, svg: ext === "svg", maxPx });
    const points = size && geo<Pt[]>("place", { widthMm, pw: size.pw, ph: size.ph, x0, y0 });
    if (!size || !points) throw new Error(t("rust.missing"));
    const { pw, ph } = size;
    const c = document.createElement("canvas");
    c.width = pw; c.height = ph;
    const ctx = c.getContext("2d")!;
    ctx.fillStyle = "#fff"; ctx.fillRect(0, 0, pw, ph); // durchsichtig = weiß = kein Laser
    ctx.drawImage(im, 0, 0, pw, ph);
    const src = pw * ph <= 1_000_000 ? c.toDataURL("image/png") : c.toDataURL("image/jpeg", 0.92);
    const gray = toGray(ctx.getImageData(0, 0, pw, ph).data, pw * ph);
    const p = presetSettings("photo");
    const img: ImageSettings = { src, pw, ph, preset: "photo", raster: p.raster, adjust: autoAdjust(gray, p.adjust), interval: 0.1, minPower: 0, overscan: 2 };
    sources.set(src, { gray, w: pw, h: ph });
    const shape = { id: newId(), type: "image", points,
      x: 0, y: 0, w: 0, h: 0, rotation: 0, millingMode: "on-line", millingDepth: -2, source: name, img };
    updatePolylineBounds(shape);
    return shape;
  } finally { URL.revokeObjectURL(url); }
}

/** Bildart zur Endung (das Bild entschlüsselt die Webansicht des Systems) */
export function imageMime(ext: string): string {
  return ext === "jpg" || ext === "jpeg" ? "image/jpeg" : ext === "bmp" ? "image/bmp" : ext === "gif" ? "image/gif" : ext === "webp" ? "image/webp"
    : ext === "avif" ? "image/avif" : ext === "svg" ? "image/svg+xml" : "image/png";
}

/** AVIF kann nicht jedes System lesen (macOS erst ab 13), oder die Datei ist kaputt: sagen, was zu tun ist */
export const imageFailText = (ext: string) => (ext === "avif" ? t("imp.avifNo") : "image");

function loadImg(url: string, ext = ""): Promise<HTMLImageElement> {
  return new Promise((res, rej) => { const im = new Image(); im.onload = () => res(im); im.onerror = () => rej(new Error(imageFailText(ext))); im.src = url; });
}

// ---------------------------------------------------------------------
// Quellbild (Graustufen) und Ergebnis zwischenspeichern
// ---------------------------------------------------------------------

const sources = new Map<string, { gray: Float32Array; w: number; h: number } | "loading">();

/** Graustufen des Quellbilds – beim ersten Mal wird geladen (danach neu zeichnen) */
export function sourceGray(img: ImageSettings): { gray: Float32Array; w: number; h: number } | null {
  const s = sources.get(img.src);
  if (s && s !== "loading") return s;
  if (!s) {
    sources.set(img.src, "loading");
    loadImg(img.src).then(im => {
      const c = document.createElement("canvas");
      c.width = im.naturalWidth; c.height = im.naturalHeight;
      const ctx = c.getContext("2d")!;
      ctx.fillStyle = "#fff"; ctx.fillRect(0, 0, c.width, c.height);
      ctx.drawImage(im, 0, 0);
      sources.set(img.src, { gray: toGray(ctx.getImageData(0, 0, c.width, c.height).data, c.width * c.height), w: c.width, h: c.height });
      window.dispatchEvent(new Event("cnc-redraw"));
    }).catch(() => sources.delete(img.src));
  }
  return null;
}

/** Größe der Form in mm (Breite = Kante unten, Höhe = Kante links) */
export function imageSizeMm(s: any): { w: number; h: number } {
  const r = geo<{ w: number; h: number }>("size", { points: s.points });
  if (!r) throw new Error("img_geo size: no answer from Rust");
  return r;
}

/** Raster-Größe (Punkte) für Form + Einstellungen; zu groß → gröber rechnen; null = Rust gab keine Antwort (dann kein Bild) */
export function gridSize(s: any, img: ImageSettings = s.img): { gw: number; gh: number; step: number } | null {
  return geo<{ gw: number; gh: number; step: number }>("grid", { points: s.points, interval: img.interval });
}

export interface Processed { burn: Float32Array; gw: number; gh: number; step: number; canvas: HTMLCanvasElement | null; tinted?: Map<string, HTMLCanvasElement> }
const results = new Map<string, { key: string; res: Processed }>();

/** Schlüssel für ein Ergebnis: alle Einstellungen (ohne das Bild selbst) + Rastergröße */
function resultKey(img: ImageSettings, gw: number, gh: number): string {
  const { src: _ignore, ...rest } = img;
  return JSON.stringify([rest, gw, gh, img.src.length, img.src.slice(-40)]);
}

/** Gerastertes Bild (burn 0…1 je Punkt, Zeile 0 = oben) – null, solange das Quellbild noch lädt */
export function processed(s: any, img: ImageSettings = s.img, withCanvas = true): Processed | null {
  const src = sourceGray(img);
  const grid = src && gridSize(s, img);
  if (!src || !grid) return null;
  const { gw, gh, step } = grid;
  const key = resultKey(img, gw, gh);
  const hit = results.get(s.id);
  if (hit && hit.key === key && (hit.res.canvas || !withCanvas)) return hit.res;
  // Hintergrund entfernen, umrechnen, verbessern, rastern – in einem Schritt in Rust (imgraster.rs als WebAssembly)
  const burn = rasterNow(src.gray, src.w, src.h, gw, gh, img.adjust || NO_ADJUST, img.raster, img.bg?.on ? img.bg.tol : null);
  if (img.mask?.length) applyMask(burn, gw, gh, img.mask);
  const res: Processed = { burn, gw, gh, step, canvas: withCanvas ? burnCanvas(burn, gw, gh) : null };
  results.set(s.id, { key, res });
  return res;
}

/**
 * Für die Zeichenfläche: Neu gerastert wird im Hintergrund-Thread (Grafikkarte, wenn möglich) – bis dahin bleibt
 * das bisherige Bild stehen (beim Skalieren gestreckt). Ändert sich nur die Größe (Skalieren mit der Maus), wird
 * erst gerechnet, wenn sie kurz still steht. Der G-Code nimmt immer das genaue Ergebnis (processed) – meist schon
 * fertig im Zwischenspeicher, also mit genau denselben Punkten wie die Vorschau.
 */
const SETTLE_MS = 250;
const sizeChange = new Map<string, { key: string; t: number }>();
let settleTimer = 0;
function displayed(s: any): Processed | null {
  const hit = results.get(s.id);
  const img: ImageSettings = s.img;
  const src = sourceGray(img);
  const grid = src && gridSize(s, img);
  if (!src || !grid) return null;
  const { gw, gh, step } = grid;
  if (hit?.res.canvas && hit.key === resultKey(img, gw, gh)) { sizeChange.delete(s.id); return hit.res; }
  if (hit?.res.canvas && (hit.res.gw !== gw || hit.res.gh !== gh)) {
    const size = `${gw}x${gh}`, now = performance.now();
    const last = sizeChange.get(s.id);
    if (!last || last.key !== size) sizeChange.set(s.id, { key: size, t: now });
    if (!last || last.key !== size || now - last.t < SETTLE_MS) {
      clearTimeout(settleTimer);
      settleTimer = window.setTimeout(() => window.dispatchEvent(new Event("cnc-redraw")), SETTLE_MS + 20);
      return hit.res;
    }
  }
  sizeChange.delete(s.id);
  if (rasterAsync(s.id, img, src, gw, gh, step)) return hit?.res.canvas ? hit.res : null;
  return processed(s);
}

/** Ergebnis einer anderen Form übernehmen (Gravur-Dialog → Bild auf dem Bett: gleiches Raster, nicht nochmal rechnen) */
export function adoptResult(fromId: string, s: any) {
  const hit = results.get(fromId);
  if (!hit) return;
  const g = gridSize(s);
  if (g && hit.key === resultKey(s.img, g.gw, g.gh)) results.set(s.id, hit);
}

// ---- Rastern im Hintergrund: in der App Rust über die Brücke (rasterRust.ts, auf allen Kernen), sonst sofort (processed) ----
type Job = { id: string; key: string; img: ImageSettings; gw: number; gh: number; step: number; done: Promise<Processed | null>; finish: (r: Processed | null) => void };
const rPending = new Map<string, Job>(); // Form-ID -> Auftrag, der gerade gerechnet wird

/** Fertig gerechnet: Maske anwenden, Vorschau bauen, merken, neu zeichnen */
function deliver(job: Job, burn: Float32Array) {
  if (rPending.get(job.id) === job) rPending.delete(job.id);
  if (job.img.mask?.length) applyMask(burn, job.gw, job.gh, job.img.mask);
  const res: Processed = { burn, gw: job.gw, gh: job.gh, step: job.step, canvas: burnCanvas(burn, job.gw, job.gh) };
  results.set(job.id, { key: job.key, res });
  job.finish(res);
  window.dispatchEvent(new Event("cnc-redraw"));
}

/**
 * Rastern im Hintergrund starten (Ergebnis landet im Zwischenspeicher, danach wird neu gezeichnet) – nur in der App.
 * null = geht nicht (dann sofort rechnen: processed). Läuft derselbe Auftrag schon, kommt dessen Ergebnis.
 */
function rasterAsync(id: string, img: ImageSettings, src: { gray: Float32Array; w: number; h: number }, gw: number, gh: number, step: number): Promise<Processed | null> | null {
  const key = resultKey(img, gw, gh);
  const running = rPending.get(id);
  if (running?.key === key) return running.done;
  // Einstellungen festhalten (der Dialog verändert sein Objekt weiter, während gerechnet wird)
  const snap: ImageSettings = { ...img, adjust: { ...(img.adjust || NO_ADJUST) }, raster: { ...img.raster } };
  const bgTol = img.bg?.on ? img.bg.tol : null;
  if (!rustRasterOn() || rasterJob(src.w, src.h, gw, gh, snap.adjust, snap.raster, bgTol) === null) return null;
  let finish: (r: Processed | null) => void = () => {};
  const done = new Promise<Processed | null>(r => { finish = r; });
  const job: Job = { id, key, img: snap, gw, gh, step, done, finish };
  rPending.set(id, job);
  rasterInRust(src.gray, src.w, src.h, gw, gh, snap.adjust, snap.raster, bgTol)
    .then(burn => deliver(job, burn))
    .catch(() => {
      // ohne Antwort über die Brücke: dasselbe Rust sofort (WebAssembly)
      if (rPending.get(id) === job) rPending.delete(id);
      try { deliver(job, rasterNow(src.gray, src.w, src.h, gw, gh, snap.adjust, snap.raster, bgTol)); } catch { finish(null); window.dispatchEvent(new Event("cnc-redraw")); }
    });
  return done;
}

/**
 * Wie processed, aber in der App im Hintergrund (Rust über die Brücke) – das Fenster bleibt bedienbar.
 * Für den Gravur-Dialog: jede Regler-Änderung rechnet sonst ein großes Foto im Hauptfenster.
 */
export async function processedAsync(s: any, img: ImageSettings = s.img): Promise<Processed | null> {
  const src = sourceGray(img);
  const grid = src && gridSize(s, img);
  if (!src || !grid) return null;
  const { gw, gh, step } = grid;
  const hit = results.get(s.id);
  if (hit && hit.key === resultKey(img, gw, gh) && hit.res.canvas) return hit.res;
  const p = rasterAsync(s.id, img, src, gw, gh, step);
  return p ? (await p) ?? processed(s, img) : processed(s, img);
}

/** Alles außerhalb der Maske löschen (Maske über eine Zeichenfläche füllen – schnell auch bei vielen Punkten) */
function applyMask(burn: Float32Array, gw: number, gh: number, rings: { u: number; v: number }[][]) {
  maskBurn(burn, gw, gh, rings);
}

/** Welt-Punkte → Bild-Anteile (u, v) für eine Bild-Form */
export function toImageUVs(s: any, q: Pt[]): { u: number; v: number }[] {
  const r = geo<{ u: number; v: number }[]>("uv", { points: s.points, q: q.map(p => ({ x: p.x, y: p.y })) });
  if (!r) throw new Error("img_geo uv: no answer from Rust");
  return r;
}
/** ein Welt-Punkt → Bild-Anteile (Fehler, wenn das Bild keine vier Ecken hat oder Rust fehlt) */
export function toImageUV(s: any, q: Pt): { u: number; v: number } {
  return toImageUVs(s, [q])[0];
}

/** Ergebnis als Bild: gebrannt = dunkelbraun, frei = helles Holz */
export function burnCanvas(burn: Float32Array, gw: number, gh: number, px: Uint8ClampedArray<ArrayBuffer> = burnPixels(burn)): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = gw; c.height = gh;
  c.getContext("2d")!.putImageData(new ImageData(px, gw, gh), 0, 0);
  return c;
}

// ---------------------------------------------------------------------
// Zeichnen, Anklicken
// ---------------------------------------------------------------------

/** Gebrannte Punkte in einer Farbe, sonst durchsichtig (Materialansicht: die Oberfläche scheint durch) */
function tintCanvas(r: Processed, c: [number, number, number]): HTMLCanvasElement {
  const key = c.join(",");
  r.tinted ??= new Map();
  const hit = r.tinted.get(key);
  if (hit) return hit;
  const cv = document.createElement("canvas");
  cv.width = r.gw; cv.height = r.gh;
  const ctx = cv.getContext("2d")!;
  ctx.putImageData(new ImageData(burnPixels(r.burn, c), r.gw, r.gh), 0, 0);
  r.tinted.set(key, cv);
  return cv;
}

/** Bild auf der Zeichenfläche (unter den Konturen); tint = Brandfarbe für die Materialansicht */
/** Fertig gerastertes Bild für die Anzeige (wie drawImageShape: lädt noch = null) – für die Rust-Ansicht (view2dRust.ts) */
export function shownImage(s: any, tint?: [number, number, number]): { canvas: HTMLCanvasElement; gw: number } | null {
  const r = displayed(s);
  return r?.canvas ? { canvas: tint ? tintCanvas(r, tint) : r.canvas, gw: r.gw } : null;
}

export function drawImageShape(ctx: CanvasRenderingContext2D, s: any, sx: (x: number) => number, sy: (y: number) => number, tint?: [number, number, number]) {
  const [p0, p1, , p3] = s.points as Pt[];
  const r = displayed(s);
  const tl = { x: sx(p3.x), y: sy(p3.y) };
  const tr = { x: sx(p3.x + p1.x - p0.x), y: sy(p3.y + p1.y - p0.y) };
  const bl = { x: sx(p0.x), y: sy(p0.y) };
  ctx.save();
  if (!r?.canvas) {
    // lädt noch: helle Fläche
    ctx.fillStyle = "rgba(236,222,196,0.25)";
    ctx.beginPath(); ctx.moveTo(tl.x, tl.y); ctx.lineTo(tr.x, tr.y); ctx.lineTo(tr.x + bl.x - tl.x, tr.y + bl.y - tl.y); ctx.lineTo(bl.x, bl.y); ctx.closePath(); ctx.fill();
    ctx.restore();
    return;
  }
  ctx.transform((tr.x - tl.x) / r.gw, (tr.y - tl.y) / r.gw, (bl.x - tl.x) / r.gh, (bl.y - tl.y) / r.gh, tl.x, tl.y);
  // stark vergrößert: Punkte scharf zeigen
  ctx.imageSmoothingEnabled = Math.hypot(tr.x - tl.x, tr.y - tl.y) / r.gw < 2;
  ctx.drawImage(tint ? tintCanvas(r, tint) : r.canvas, 0, 0);
  ctx.restore();
}


// ---------------------------------------------------------------------
// G-Code: Zeile für Zeile, abwechselnd hin und zurück
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// Bild teilen
// ---------------------------------------------------------------------

/**
 * Bild an senkrechten (u) und waagerechten (v) Schnitten (Anteile 0…1) in einzelne Bilder teilen –
 * jedes Stück bekommt seinen Ausschnitt als eigenes Quellbild und dieselben Gravur-Einstellungen.
 */
export async function splitImage(s: any, cutsU: number[], cutsV: number[]): Promise<any[]> {
  const img: ImageSettings = s.img;
  const im = await loadImg(img.src);
  const cuts = geo<{ us: number[]; vs: number[] }>("cuts", { u: cutsU, v: cutsV });
  if (!cuts) throw new Error(t("rust.missing"));
  const { us, vs } = cuts;
  const out: any[] = [];
  for (let i = 0; i < us.length - 1; i++) for (let j = 0; j < vs.length - 1; j++) out.push(cutOut(s, im, us[i], us[i + 1], vs[j], vs[j + 1]));
  return out;
}

/** Ausschnitt u0…u1 × v0…v1 (Anteile 0…1) eines Bildes als eigenes Bild mit denselben Gravur-Einstellungen */
function cutOut(s: any, im: HTMLImageElement, u0: number, u1: number, v0: number, v1: number): any {
  const img: ImageSettings = s.img;
  // Ecken des Stücks, Stelle im Bild und die Maske in den Anteilen des Stücks (Rust)
  const r = geo<{ points: Pt[]; sx: number; sy: number; pw: number; ph: number; mask?: { u: number; v: number }[][] }>("piece",
    { points: s.points, u0, u1, v0, v1, W: im.naturalWidth, H: im.naturalHeight, ...(img.mask ? { mask: img.mask } : {}) });
  if (!r) throw new Error(t("rust.missing"));
  const { sx, sy, pw, ph, mask } = r;
  const c = document.createElement("canvas");
  c.width = pw; c.height = ph;
  const ctx = c.getContext("2d")!;
  ctx.fillStyle = "#fff"; ctx.fillRect(0, 0, pw, ph);
  ctx.drawImage(im, sx, sy, pw, ph, 0, 0, pw, ph);
  const src = pw * ph <= 1_000_000 ? c.toDataURL("image/png") : c.toDataURL("image/jpeg", 0.92);
  const piece = { ...JSON.parse(JSON.stringify(s)), id: newId(), points: r.points,
    img: { ...JSON.parse(JSON.stringify({ ...img, src: "" })), src, pw, ph, ...(mask ? { mask } : {}) } };
  delete piece.groupId;
  delete piece.gen;
  updatePolylineBounds(piece);
  return piece;
}

/**
 * Bild auf ein Rechteck zuschneiden (Welt-Pixel, für gerade liegende Bilder) – für „Großes Teil teilen“: jedes Stück
 * bekommt den Teil des Bildes, der in seinem Rahmen liegt. null = vom Bild liegt dort nichts.
 */
export async function cropImage(s: any, box: { minX: number; minY: number; maxX: number; maxY: number }): Promise<any | null> {
  const c = geo<{ u0: number; u1: number; v0: number; v1: number }>("crop", { points: s.points, minX: box.minX, minY: box.minY, maxX: box.maxX, maxY: box.maxY });
  return c && cutOut(s, await loadImg(s.img.src), c.u0, c.u1, c.v0, c.v1);
}
