/**
 * LASER-AUFTRAG FÜR RUST (src-tauri/src/lasergcode.rs) – Linien, Füllen und Bildgravur
 *
 * Der Auftrag entsteht in Rust (src-tauri/src/laserjob.rs, als WebAssembly): Ebene je Form (mit eigenen Werten der Form),
 * Reihenfolge der Ebenen, Bahnen in mm, Startpunkt/Richtung von Hand, Freischnitt und Haltestege (cutplan.rs). Den G-Code
 * rechnet Rust daraus: Füll-Linien, Ringe, Reihenfolge, Umwege um ausgeschnittene Teile, Ecken-Leistung, Überlauf, Z je
 * Durchgang und den Text. Hier nur, was das Fenster weiß: Ebenen, Einstellungen, Texte der Sprache, Größe der
 * Arbeitsfläche – und die gerasterten Bildpunkte (processed in raster/imageShape.ts, Rust), die als Rohdaten mitgehen
 * (laserBody). Ein Bild, das noch lädt, gibt { no: Grund } – dann gibt es keinen G-Code, sondern eine Meldung.
 * Geprüft gegen tests/fixtures/lasergcode-cases.json.gz und cutplan-cases.json.gz.
 */
import { bedSizeMm } from "./editor/editorState";
import { getLayers, activeLayer, laserSettings } from "./laserLayers";
import { t, tMm } from "./i18n/i18n";
import { noteLaserLayer, planRecording } from "./planRust";
import { rustNow } from "./wasm/rustNow";
import { processed } from "./raster/imageShape";

/** gleiche Zahl wie JOB_VERSION in lasergcode.rs – ändern, wenn sich der Auftrag ändert */
export const LASER_JOB_VERSION = 2;

/** Bildpunkte der Bilder eines Auftrags, in der Reihenfolge ihrer `offset`-Angaben */
const jobBlobs = new WeakMap<object, Uint8Array[]>();

// die Texte, die der G-Code braucht (Rust macht sie kommentar-tauglich), und die Hinweise
const TEXTS = ["gc.unitMm", "gc.absolute", "lgc.header", "lgc.m4", "lgc.m3", "lgc.zUp", "lgc.airOn", "lgc.pass", "lgc.fill", "gc.orderOpt",
  "lgc.zDown", "lgc.leadIn", "gc.tab", "lgc.zBack", "lgc.airOff", "lgc.laserOff", "gc.park", "gc.end", "gc.avoid", "lgc.layer", "lgc.image"];
const WARN_KEYS = ["lgw.openNoFill", "lgw.ringRest", "lgw.tooManyLines", "lgw.zStep", "cut.startInTab", "tcard.w.zJob"];
const MODES = ["line", "fill", "fill+line"];

export function laserJob(shapes: any[]): Record<string, unknown> | { no: string } {
  if (!shapes.length) return { no: "no shapes" };
  // Bilder: die gerasterten Punkte bleiben hier (Rohdaten für laserBody), Rust bekommt nur ihre Maße
  const blobs = new Map<number, Uint8Array>();
  const sent = shapes.map((s, i) => {
    if (s?.type !== "image") return s;
    const r = processed(s, s.img, false);
    if (!r) return null;
    const gray = s.img.raster.method === "gray";
    // Graustufen: die Helligkeit je Punkt als 32-Bit-Zahl; sonst ein Byte je Punkt (Laser an = 1)
    // (eine einfache Schleife: bei 12 Millionen Punkten ist Uint8Array.from mit einer Funktion zehnmal langsamer)
    let blob: Uint8Array;
    if (gray) blob = new Uint8Array(r.burn.buffer, r.burn.byteOffset, r.burn.byteLength);
    else { const burn = r.burn, n = burn.length; blob = new Uint8Array(n); for (let k = 0; k < n; k++) if (burn[k] >= 0.5) blob[k] = 1; }
    blobs.set(i, blob);
    return { ...s, img: { gw: r.gw, gh: r.gh, gray, len: blob.length, overscan: s.img.overscan, minPower: s.img.minPower } };
  });
  if (sent.includes(null)) return { no: "an image is not loaded yet" };
  const rec = planRecording();
  const r = rustNow<{ job?: Record<string, unknown>; blobOrder?: number[]; no?: string; record?: { input: unknown; out: unknown }[] }>("laser_job", {
    shapes: sent, layers: getLayers(), active: activeLayer, settings: laserSettings,
    // Arbeitsfläche: Umwege bleiben darauf (ohne Seite, z. B. in Tests, keine Grenze)
    bed: typeof document !== "undefined" ? bedSizeMm() : null,
    tmm: Object.fromEntries(TEXTS.map(k => [k, tMm(k)])),
    t: Object.fromEntries(MODES.map(m => ["laser.mode." + m, t("laser.mode." + m)])),
    warnTexts: Object.fromEntries(WARN_KEYS.map(k => [k, t(k)])),
    record: rec,
  });
  if (!r) throw new Error("laser job: no answer from Rust (WebAssembly)");
  // beim Erzeugen des G-Codes: die Planung je Ebene für den festgehaltenen Test merken (planRust.ts)
  if (rec) for (const x of r.record ?? []) noteLaserLayer(x.input, x.out);
  if (!r.job) return { no: r.no ?? "no job" };
  jobBlobs.set(r.job, (r.blobOrder ?? []).map(i => blobs.get(i)!));
  return r.job;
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
