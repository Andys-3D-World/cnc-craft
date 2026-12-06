/**
 * GEBURTSBUCHSTABE – Fenster (Generatoren): Buchstabe + Schrift + Höhe, Name, Geburtsdatum, Uhrzeit/Größe/Gewicht,
 * bis zu 3 eigene Bilder (PNG, JPG, SVG …) und kleine Motive. Die Aufteilung macht birthLetter.ts; hier werden die
 * Texte nachgezeichnet, die Vorschau gezeigt und alles als eine Gruppe aufs Bett gelegt:
 *   Umriss → stärkste Linien-Ebene (schneiden)   Name → Füll-Ebene (gravieren, an der Fräse Tasche)
 *   Datum, Daten, Symbole, Motive → schwächste Linien-Ebene (Einzellinien)   Bilder → Füll-Ebene (Bild gravieren)
 * Fremder Text (Name, Daten, Dateinamen) kommt nie ins innerHTML – nur als Geometrie bzw. textContent.
 */
import { icon } from "../ui/icons";
import { editImages, loadSettings, saveSettings, editContext } from "./genRun";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import polygonClipping from "polygon-clipping";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId, createPolyline } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { traceTextWithFont } from "./textTool";
import { traceSingleLine } from "./singleLine";
import { createFontPicker } from "./fontPicker";
import { createImageShape } from "../raster/imageShape";
import { getLayers } from "../laserLayers";
import { t, currentLanguage, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { MOTIF_KINDS, type Box, type Line, type XY, type MotifKind, type Layout, type LayoutInput } from "../birthLetter";

const KEY = "cnc_craft_birth";
interface Opts {
  letter: string; letterFont: string; height: number; margin: number; bold: number;
  name: string; nameFont: string; nameSize: number;
  date: string; time: string; length: string; weight: string; feet: boolean;
  infoSize: number; motifs: MotifKind[]; motifCount: number; motifSize: number;
}
const DEF: Opts = { letter: "", letterFont: "Nunito", height: 200, margin: 5, bold: 7, name: "Milo", nameFont: "Dancing Script", nameSize: 16,
  date: "", time: "", length: "", weight: "", feet: true, infoSize: 4, motifs: ["heart", "star", "leaf"], motifCount: 14, motifSize: 9 };
const STR = ["letter", "letterFont", "name", "nameFont", "date", "time", "length", "weight"] as const;
const NUMS = ["height", "margin", "bold", "nameSize", "infoSize", "motifCount", "motifSize"] as const;

function load(): Opts {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: Opts = { ...DEF };
    for (const k of STR) if (typeof s[k] === "string") o[k] = s[k].slice(0, 60);
    for (const k of NUMS) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    if (typeof s.feet === "boolean") o.feet = s.feet;
    if (Array.isArray(s.motifs)) o.motifs = s.motifs.filter((m: any) => MOTIF_KINDS.includes(m));
    return o;
  } catch { return { ...DEF }; }
}

/** eigenes Bild (nur im Speicher, nicht in den Einstellungen) */
interface Pic { name: string; bytes: Uint8Array; ratio: number; src: string }

interface Built {
  letter: MultiPolygon; nameArea: MultiPolygon; lines: Line[]; images: { pic: Pic; box: Box }[];
  layout: Layout; w: number; h: number;
  input: LayoutInput; // was layoutBirth bekam
}

/** was aufs Bett kommt */
type Placed = Pick<Built, "letter" | "nameArea" | "lines" | "images" | "w" | "h">;

const f = (v: number, n = 1) => String(Number(v.toFixed(n)));

const mapMp = (m: MultiPolygon, fn: (p: XY) => XY): MultiPolygon => m.map(poly => poly.map(r => r.map(p => fn(p as XY))));

/** nachgezeichnete Schrift auf ihre echten Außenmaße bringen: links unten bei (0, 0), w/h = Breite/Höhe */
function normalize(area: MultiPolygon, lines: Line[]): { area: MultiPolygon; lines: Line[]; w: number; h: number } {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  const take = ([x, y]: XY | [number, number]) => { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); };
  for (const poly of area) for (const p of poly[0]) take(p as XY);
  for (const l of lines) for (const p of l.pts) take(p);
  if (!isFinite(x0)) return { area: [], lines: [], w: 0, h: 0 };
  const mv = ([x, y]: XY): XY => [x - x0, y - y0];
  return { area: mapMp(area, mv), lines: lines.map(l => ({ closed: l.closed, pts: l.pts.map(mv) })), w: x1 - x0, h: y1 - y0 };
}

/** Text als Fläche (Gerade/Ungerade) oder – bei Einzellinien-Schrift – als Linien */
async function traceArea(text: string, font: string, bold: boolean): Promise<{ area: MultiPolygon; lines: Line[]; w: number; h: number }> {
  const tr = (await traceTextWithFont({ text, font, heightMm: 10, bold, italic: false, align: "center", lineSpacing: 140, letterSpacing: 0 })).traced;
  const loops = tr.loops.map(l => l.map(p => [p.x, p.y] as XY));
  if (tr.closed?.some(c => !c)) return normalize([], loops.map((pts, i) => ({ pts, closed: tr.closed?.[i] !== false })));
  const rings: Polygon[] = loops.filter(l => l.length >= 3).map(l => [[...l, l[0]]]);
  const area = rings.length ? (rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1))) : [];
  return normalize(area, []);
}

async function traceLine(text: string): Promise<{ lines: Line[]; w: number; h: number }> {
  const tr = await traceSingleLine({ text, font: "", heightMm: 10, bold: false, italic: false, align: "left", lineSpacing: 170, letterSpacing: 0 });
  return normalize([], tr.loops.map((l, i) => ({ pts: l.map(p => [p.x, p.y] as XY), closed: tr.closed?.[i] ?? false })));
}

function formatDate(iso: string): string {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(iso)) return "";
  const [y, m, d] = iso.split("-").map(Number);
  try { return new Intl.DateTimeFormat(currentLanguage(), { day: "numeric", month: "long", year: "numeric" }).format(new Date(y, m - 1, d)); }
  catch { return `${d}.${m}.${y}`; }
}

const IMAGE_TYPES = "image/png,image/jpeg,image/webp,image/avif,.avif,image/gif,image/bmp,image/svg+xml,.svg";

/** Werte beim Öffnen: gespeichert, Datum = heute, wenn keins */
function initOpts(): Opts {
  const init = load();
  if (!init.date) { const n = new Date(); init.date = `${n.getFullYear()}-${String(n.getMonth() + 1).padStart(2, "0")}-${String(n.getDate()).padStart(2, "0")}`; }
  return init;
}

/** Bild aus einer Datei lesen (Seitenverhältnis und Vorschau-Adresse) */
async function readPic(file: File): Promise<Pic> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  const probe = await createImageShape(file.name, bytes, 100, 0, 0);
  return { name: file.name.slice(0, 80), bytes, ratio: probe.img.ph / probe.img.pw, src: probe.img.src };
}

/** Texte für das Rust-Fenster */
function rustTexts(): Record<string, string> {
  const out: Record<string, string> = Object.fromEntries([...keysWithPrefix("birth."), "dlg.cancel"].map(k => [k, t(k)]));
  out._icon = icon("birth", 20);
  return out;
}

/** Werte merken, alles aufs Bett, melden – für beide Fenster */
async function insertBirth(o: Opts, b: Placed, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, o);
  await placeBirth(b, o.name.trim() || t("birth.title"));
  log(t("birth.done", { w: f(b.w), h: f(b.h) }));
  done();
}

export function openBirthLetterDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/birth.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const pics: Pic[] = editImages().slice(0, 3);
    const list = () => JSON.stringify(pics.map(p => ({ name: p.name, ratio: p.ratio, src: p.src })));
    // Schrift, Datum in der Sprache und die Bilder bleiben beim Fenster
    const host = {
      trace: (text: string, font: string, bold: boolean, cb: (json: string) => void) => {
        void traceArea(text, font, bold).then(r => cb(JSON.stringify(r)), () => cb("{}"));
      },
      traceLine: (text: string, cb: (json: string) => void) => { void traceLine(text).then(r => cb(JSON.stringify(r)), () => cb("{}")); },
      dateText: (iso: string) => formatDate(iso),
      fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
      pickImage: (slot: number, cb: (json: string) => void) => {
        const inp = document.createElement("input");
        inp.type = "file";
        inp.accept = IMAGE_TYPES;
        inp.onchange = async () => {
          const file = inp.files?.[0];
          if (!file) return;
          try { pics[Math.min(slot, pics.length)] = await readPic(file); cb(list()); } catch { log(t("birth.imageFail")); }
        };
        inp.click();
      },
      dropImage: (i: number) => { pics.splice(i, 1); return list(); },
    };
    ui!.open_birth_letter_dialog(JSON.stringify(rustTexts()), JSON.stringify(initOpts()), list(), host, (json: string) => {
      const { o, b } = JSON.parse(json) as { o: Opts; b: Omit<Placed, "images"> & { images: { i: number; box: Box }[] } };
      void insertBirth(o, { ...b, images: b.images.filter(x => pics[x.i]).map(x => ({ pic: pics[x.i], box: x.box })) }, log, done);
    });
  }));
}

async function placeBirth(b: Placed, name: string) {
  const st = app();
  const bed = bedSizeMm();
  const dx = bed.w / 2 - b.w / 2, dy = bed.h / 2 - b.h / 2;
  const px = (m: MultiPolygon): MultiPolygon => mapMp(m, ([x, y]) => [(x + dx) * MM_TO_PIXEL, (y + dy) * MM_TO_PIXEL]);
  const layers = getLayers();
  const lineLayers = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power);
  const cutL = lineLayers[0], markL = lineLayers[lineLayers.length - 1], fillL = layers.find(l => l.mode === "fill");
  const groupId = "birth-" + newId(), source = name.slice(0, 40);
  const made: any[] = [];
  for (const { pic, box } of b.images) {
    // Bild genau ins Kästchen (Seitenverhältnis bleibt): Breite = kleinere Seite passend
    const w = Math.min(box.w, box.h / pic.ratio), h = w * pic.ratio;
    const im = await createImageShape(pic.name, pic.bytes, w, box.x + (box.w - w) / 2 + dx, box.y + (box.h - h) / 2 + dy);
    if (fillL) im.laserLayerId = fillL.id;
    made.push({ ...im, groupId, source });
  }
  made.push(...toShapes(px(b.nameArea), fillL ? { laserLayerId: fillL.id } : {}).map(s => ({ ...s, groupId, millingMode: "pocket", millingDepth: -0.5, source })));
  for (const l of b.lines) if (l.pts.length >= 2)
    made.push(createPolyline(l.pts.map(([x, y]) => ({ x: (x + dx) * MM_TO_PIXEL, y: (y + dy) * MM_TO_PIXEL })), l.closed, "on-line",
      { ...(markL ? { laserLayerId: markL.id } : {}), millingDepth: -0.3, isScore: true, groupId, source }));
  made.push(...toShapes(px(b.letter), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
