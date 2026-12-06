/**
 * LASER-AUFTRAG FÜR RUST (src-tauri/src/lasergcode.rs) – Linien, Füllen und Bildgravur
 *
 * laserJob() liest Ebenen, Einstellungen, Sprachdatei und die Formen und sammelt das in EIN Objekt, das sich als JSON
 * verschicken lässt (Ebenen ordnen, Bahnen der Formen, Startpunkt/Richtung von Hand). Freischnitt und Haltestege je
 * Kontur plant Rust (cutplan.rs); den G-Code rechnet Rust daraus: Füll-Linien, Ringe, Reihenfolge, Umwege um
 * ausgeschnittene Teile, Ecken-Leistung, Überlauf, Z je Durchgang und den Text.
 * Bildgravur: die gerasterten Bildpunkte (processed in raster/imageShape.ts, Rust) gehen als Rohdaten mit (laserBody).
 * Ein Bild, das noch lädt, gibt { no: Grund } – dann gibt es keinen G-Code, sondern eine Meldung.
 * Geprüft gegen tests/fixtures/lasergcode-cases.json.gz und cutplan-cases.json.gz.
 */
import { MM_TO_PIXEL, shapeToPaths, type Pt } from "./shapeTransform";
import { polygonArea } from "./polyOffset";
import { bedSizeMm } from "./editor/editorState";
import { cutDirOf, cutStartOf } from "./cutSetting";
import { getLayers, effectiveLayer, laserSettings, layerHasFill, layerHasLine, type LaserLayer } from "./laserLayers";
import { foldLayersFirst } from "./foldBox";
import { t, ascii, tMm } from "./i18n/i18n";
import { scanOffsetAt } from "./scanOffset";
import { orderByStage } from "./testCard";
import { noteLaserLayer, plain, planRecording, shapeCutData } from "./planRust";
import { rustOnly } from "./wasm/rustNow";
import { processed } from "./raster/imageShape";

/** gleiche Zahl wie JOB_VERSION in lasergcode.rs – ändern, wenn sich der Auftrag ändert */
export const LASER_JOB_VERSION = 2;

/** Bildpunkte der Bilder eines Auftrags, in der Reihenfolge ihrer `offset`-Angaben */
const jobBlobs = new WeakMap<object, Uint8Array[]>();

const TEXTS = ["gc.unitMm", "gc.absolute", "lgc.header", "lgc.m4", "lgc.m3", "lgc.zUp", "lgc.airOn", "lgc.pass", "lgc.fill", "gc.orderOpt",
  "lgc.zDown", "lgc.leadIn", "gc.tab", "lgc.zBack", "lgc.airOff", "lgc.laserOff", "gc.park", "gc.end", "gc.avoid"];
const WARN_KEYS = ["lgw.openNoFill", "lgw.ringRest", "lgw.tooManyLines", "lgw.zStep", "cut.startInTab", "tcard.w.zJob"];

const xy = (p: Pt) => [p.x, p.y];
const fin = (v: unknown, d = 0) => (typeof v === "number" && Number.isFinite(v) ? v : d);

export function laserJob(shapes: any[]): Record<string, unknown> | { no: string } {
  if (!shapes.length) return { no: "no shapes" };
  // ---- Formen nach Ebene, Reihenfolge der Ebenen (wie generateLaserGcode) ----
  const byLayer = new Map<string, any[]>();
  const layerById = new Map<string, LaserLayer>();
  for (const s of shapes) {
    const l = effectiveLayer(s);
    if (!l) continue;
    if (!byLayer.has(l.id)) { byLayer.set(l.id, []); layerById.set(l.id, l); }
    byLayer.get(l.id)!.push(s);
  }
  const rank = new Map(getLayers().map((l, i) => [l.id, i]));
  const sorted = [...layerById.values()].sort((a, b) => (rank.get(a.id.split("~")[0]) ?? 0) - (rank.get(b.id.split("~")[0]) ?? 0));
  const foldIds = new Set(shapes.filter(s => s.foldLine).map(s => effectiveLayer(s)?.id));
  const order = orderByStage(foldLayersFirst(sorted, l => foldIds.has(l.id)));

  const layers: unknown[] = [];
  const blobs: Uint8Array[] = [];
  let offset = 0;
  for (let li = 0; li < order.length; li++) {
    const layer = order[li], list = byLayer.get(layer.id)!;
    // ---- Bilder (Bildgravur): Lage in mm und die gerasterten Punkte (gerastert und als G-Code nur in Rust: lasergcode.rs) ----
    const images: unknown[] = [];
    for (const s of list) {
      if (s.type !== "image") continue;
      const r = processed(s, s.img, false);
      if (!r) return { no: "an image is not loaded yet" };
      const [p0, p1, , p3] = s.points as Pt[];
      const gray = s.img.raster.method === "gray";
      // Graustufen: die Helligkeit je Punkt als 32-Bit-Zahl; sonst ein Byte je Punkt (Laser an = 1)
      // (eine einfache Schleife: bei 12 Millionen Punkten ist Uint8Array.from mit einer Funktion zehnmal langsamer)
      let blob: Uint8Array;
      if (gray) blob = new Uint8Array(r.burn.buffer, r.burn.byteOffset, r.burn.byteLength);
      else { const burn = r.burn, n = burn.length; blob = new Uint8Array(n); for (let i = 0; i < n; i++) if (burn[i] >= 0.5) blob[i] = 1; }
      images.push({
        comment: `(${ascii(tMm("lgc.image", { name: s.source || "", rows: "{rows}" }))})`,
        o: [p0.x / MM_TO_PIXEL, p0.y / MM_TO_PIXEL],
        ex: [(p1.x - p0.x) / MM_TO_PIXEL, (p1.y - p0.y) / MM_TO_PIXEL], ey: [(p3.x - p0.x) / MM_TO_PIXEL, (p3.y - p0.y) / MM_TO_PIXEL],
        overscan: fin(s.img.overscan), minPower: fin(s.img.minPower), gray, gw: r.gw, gh: r.gh, offset,
      });
      blobs.push(blob);
      offset += blob.length;
    }
    const both = layer.mode === "fill+line";
    const fillF = both ? layer.fillSpeed : layer.speed;
    // ---- Bahnen in mm, Startpunkt/Richtung von Hand ----
    const closed: Pt[][] = [], open: Pt[][] = [];
    const closedShape = new Map<Pt[], any>();
    const fixedOpen = new Set<Pt[]>();
    // für die Planung in Rust (cutplan.rs): die rohen Pfade mit dem, was an ihrer Form gesetzt ist
    const rec = planRecording(), rustClosed: unknown[] = [], rustOpen: unknown[] = [];
    const raws: { shape: any; closed: boolean; pts: Pt[]; cut: ReturnType<typeof shapeCutData> }[] = [];
    for (const s of list) {
      for (const p of shapeToPaths(s)) {
        if (p.pts.length < 2) continue;
        const raw = plain(p.pts.map(q => ({ x: q.x / MM_TO_PIXEL, y: q.y / MM_TO_PIXEL })));
        const cut = shapeCutData(s);
        if (p.closed) rustClosed.push({ pts: raw, cut });
        else rustOpen.push([raw, cutDirOf(s)]);
        raws.push({ shape: s, closed: !!p.closed, pts: raw, cut });
      }
    }
    // Richtung und Startpunkt von Hand anwenden: nur Rust (cutplan.rs, applyCuts)
    const applied = raws.length ? rustOnly<Pt[][]>("cutplan_parts", { op: "applyCuts", paths: raws.map(r => ({ pts: r.pts, closed: r.closed, cut: r.cut })) }, "applyCuts",
      (x: unknown) => x, (x: any) => Array.isArray(x) && x.length === raws.length && x.every((l: any) => Array.isArray(l) && l.length >= 2)) : [];
    raws.forEach((r, k) => {
      const pts = applied[k];
      (r.closed ? closed : open).push(pts);
      if (r.closed) closedShape.set(pts, r.shape);
      else if (cutDirOf(r.shape)) fixedOpen.add(pts);
    });
    // ---- Linie: Freischnitt und Haltestege je Kontur, kleine (innere) Konturen zuerst, offene Linien am Anfang ----
    // Freischnitt und Haltestege je Kontur plant nur Rust (cutplan.rs, im Fenster als WebAssembly)
    let startInTab = 0;
    let plans: { pts: Pt[]; lead: Pt | null; runs: Pt[][] | null; shape: any; area: number }[] = [];
    if (layerHasLine(layer)) {
      const input = { leadIn: layer.leadIn, closed: rustClosed, open: rustOpen };
      type LaserPlan = { closed: { pts: Pt[]; lead: Pt | null; runs: Pt[][] | null }[]; open: Pt[][]; startInTab: number };
      const r = rustOnly<LaserPlan>("plan_check", { job: { plasma: [], laser: [input] } }, "laserPlan", (x: any) => x?.laser?.[0],
        (x: any) => !!x && Array.isArray(x.closed) && x.closed.length === closed.length && Number.isInteger(x.startInTab));
      startInTab = r.startInTab;
      plans = closed.map((pts, k) => ({ ...r.closed[k], shape: closedShape.get(pts), area: Math.abs(polygonArea(pts)) }));
      if (rec) noteLaserLayer(input, r);
    }
    const paths = !layerHasLine(layer) ? [] : [
      ...open.map(pts => ({ pts: pts.map(xy), closed: false, lead: null, runs: null, reversible: !fixedOpen.has(pts), freeStart: false, area: 0 })),
      ...plans.map(p => ({ pts: p.pts.map(xy), closed: true, lead: p.lead ? xy(p.lead) : null, runs: p.runs ? p.runs.map(r => r.map(xy)) : null,
        reversible: false, freeStart: cutStartOf(p.shape) === null, area: p.area })).sort((a, b) => a.area - b.area)
    ];
    const rad = (deg: number) => (deg * Math.PI) / 180;
    layers.push({
      // Überschrift der Ebene (mit ihrem Namen) fertig als Kommentar; alle anderen Kommentare setzt Rust aus `texts`
      head: `(${ascii(tMm("lgc.layer", { i: li + 1, name: layer.name, mode: t("laser.mode." + layer.mode), p: layer.power, f: layer.speed, x: layer.passes }))})`,
      name: String(layer.name), hasFill: layerHasFill(layer), hasLine: layerHasLine(layer), both,
      power: layer.power, speed: layer.speed, fillPower: layer.fillPower, fillSpeed: layer.fillSpeed, passes: layer.passes,
      // Versatz hin/zurück (scanOffset.ts): fester Wert der Testkarte, sonst aus der Tabelle der Einstellungen
      scanMm: layer.scanMm ?? scanOffsetAt(laserSettings.scanOffsets, fillF),
      zOff: fin(layer.zOff), air: !!layer.air, interval: layer.interval, fillKind: String(layer.fillKind ?? ""),
      // Winkel der Füll-Linien: Kosinus/Sinus wie die frühere Füllung im Fenster gerechnet (Rusts letzte Stelle kann abweichen); +90° für „über Kreuz“
      ca: Math.cos(rad(layer.angle)), sa: Math.sin(rad(layer.angle)), ca90: Math.cos(rad(layer.angle + 90)), sa90: Math.sin(rad(layer.angle + 90)),
      overcut: fin(layer.overcut), zStep: fin(Number(layer.zStep)), thickness: fin(layer.thickness),
      images, closed: closed.map(l => l.map(xy)), open: open.length,
      paths: paths.map(({ area: _area, ...p }) => p), startInTab,
    });
  }
  const job = {
    version: LASER_JOB_VERSION,
    sMax: laserSettings.sMax, dynamic: !!laserSettings.dynamic, avoidCut: !!laserSettings.avoidCut, optimizeOrder: !!laserSettings.optimizeOrder,
    // Ecken-Leistung nur ohne M4 (mit M4 regelt das Board selbst)
    corner: laserSettings.cornerPower && !laserSettings.dynamic ? { accel: laserSettings.cornerAccel, deviation: 0.02, minPct: laserSettings.cornerMin } : null,
    // Arbeitsfläche: Umwege bleiben darauf (ohne Seite, z. B. in Tests, keine Grenze)
    bed: typeof document !== "undefined" ? bedSizeMm() : null,
    // Fokus-Leiter der Testkarte: der Job fährt Z von selbst
    zJob: shapes.some(s => Number(s.laserOverride?.zOff) > 0),
    layers,
    texts: Object.fromEntries(TEXTS.map(k => [k, ascii(tMm(k))])),
    warnTexts: Object.fromEntries(WARN_KEYS.map(k => [k, t(k)])),
  };
  // nur Zahlen, die JSON unverändert überträgt
  let ok = true;
  JSON.stringify(job, (_k, v) => { if (typeof v === "number" && !Number.isFinite(v)) ok = false; return v; });
  if (!ok) return { no: "a value is not a number" };
  jobBlobs.set(job, blobs);
  return job;
}

/** Der Auftrag als Rohdaten für den Befehl laser_generate: 4 Bytes Länge, der Auftrag als JSON, dann die Bildpunkte */
export function laserBody(job: Record<string, unknown>): Uint8Array {
  const json = new TextEncoder().encode(JSON.stringify(job)), blobs = jobBlobs.get(job) ?? [];
  const out = new Uint8Array(4 + json.length + blobs.reduce((n, b) => n + b.length, 0));
  new DataView(out.buffer).setUint32(0, json.length, true);
  out.set(json, 4);
  let at = 4 + json.length;
  for (const b of blobs) { out.set(b, at); at += b.length; }
  return out;
}
