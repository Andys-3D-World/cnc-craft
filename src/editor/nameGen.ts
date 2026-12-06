/**
 * NAMEN-GENERATOR (Extras → Namen-Generator)
 *
 * Ein Name wird zu einem zusammenhängenden Schriftzug, der in einem Stück ausgeschnitten werden kann:
 *  - die Buchstaben (Schrift aus fonts.ts, Abstand auch negativ = überlappen) werden vereinigt
 *  - Verbindung: keine (Schreibschrift berührt sich selbst), Grundlinie (Steg unter den Buchstaben) oder
 *    Umriss (Versatz um alle Buchstaben, Innenräume gefüllt – die Buchstaben auf Wunsch als Gravur obendrauf)
 *  - beliebig viele Symbole (Formen-Bibliothek, nameIcons.ts, eigenes SVG): im Raster anklicken, in der Vorschau
 *    hinziehen, Größe/Drehung einstellen; sie werden mit dem Namen vereinigt. Aufhänger als Ring oder Loch
 *  - Ritzlinien: wo sich Buchstaben überlappen, bleibt die Kante des oberen als Gravurlinie (nameConnect.ts) –
 *    dafür wird jeder Buchstabe einzeln nachgezeichnet. Fettung macht dünne Schriften stabiler.
 *  - Fertige Breite: der Schriftzug wird so skaliert, dass er genau so breit wird
 *  (Weihnachtskugel und -stern mit Namen gibt es im Weihnachtsschmuck-Generator, editor/ornamentGen.ts)
 * Die Vorschau zeigt, ob alles ein Teil ist (sonst Warnung mit der Anzahl). Rechnung in mm mit polygon-clipping,
 * „Aufs Bett“ legt das Ergebnis als Gruppe in die Bettmitte.
 */
import { icon } from "../ui/icons";
import { loadSettings, matchDefaults, saveSettings, editContext } from "./genRun";
import polygonClipping, { MultiPolygon, Polygon, Ring } from "polygon-clipping";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, Pt, newId, makeRectPoints, makeEllipsePoints, createPolyline } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { traceTextWithFont, traceGlyphsWithFont, TracedText, TextParams } from "./textTool";
import { NAME_ICONS } from "./nameIcons";
import { parseSvg } from "../importers/svgImport";
import { grow, union, bounds, overlapScores, clipLines, outlineLines, scaleArea, scaleLines, rotateArea, ScoreLine, XY } from "../nameConnect";
import { createFontPicker } from "./fontPicker";
import { SHAPES } from "./shapeLibrary";
import { getLayers } from "../laserLayers";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";

export type Connect = "none" | "baseline" | "outline";
export type Hanger = "none" | "ringLeft" | "ringTop" | "hole";
export type Inner = "engrave" | "cut" | "layer" | "score";

export interface NameOptions {
  text: string; font: string; bold: boolean;
  height: number;      // Großbuchstaben-Höhe (mm)
  spacing: number;     // zusätzlicher Buchstabenabstand (mm), negativ = überlappen
  connect: Connect;
  bar: number;         // Dicke der Grundlinie (mm)
  outline: number;     // Abstand des Umrisses (mm)
  inner: Inner;        // Umriss: Buchstaben gravieren, ausschneiden oder als eigenes Teil (Rückplatte)
  syms: NameSym[];     // Symbole am Namen
  hanger: Hanger;
  holeD: number;       // Loch-Ø des Aufhängers (mm)
  score: boolean;      // Ritzlinien, wo sich Buchstaben/Symbole überlappen
  thicken: number;     // Fettung: jeder Buchstabe wächst um so viel (mm), Innenräume bleiben
  width: number;       // fertige Breite (mm), 0 = die Höhe gilt
  own: XY[][];         // eigenes Symbol (Ringe aus einem SVG, mm, y nach oben) für id = "own"
}

/**
 * Ein Symbol am Namen. Maße in Großbuchstaben-Höhen (so wächst es mit der Schrift mit):
 * unten links bei x/y, bezogen auf die Grundlinie und – je nach a – die linke (0) oder rechte (1) Kante des Namens
 * (Symbole am Ende bleiben am Ende, wenn der Name länger wird). s = Höhe, r = Drehung in Grad.
 */
export interface NameSym { id: string; a: 0 | 1; x: number; y: number; s: number; r: number }

export const NAME_SYMBOLS = ["heart", "star5", "star6", "moon", "drop", "leaf", "paw", "flower", "tree", "cloud", "bolt", "check"];

export interface NameResult {
  cut: MultiPolygon; engrave: MultiPolygon;
  top: MultiPolygon;   // „eigenes Teil“: Schriftzug, der auf die Rückplatte (cut) geklebt wird
  syms: MultiPolygon[]; // jedes Symbol einzeln (für die Vorschau: anklicken und ziehen)
  origin: XY; unit: number; // Kante links/rechts des Namens (x0, x1) auf der Grundlinie bzw. mm je Großbuchstaben-Höhe
  originR: number;
  lines: ScoreLine[];  // Gravurlinien (Ritzlinien an Überlappungen, Konturen bei „als Linie gravieren“)
  linesTop: boolean;   // Linien gehören zum Schriftzug („eigenes Teil“), nicht zur Rückplatte
  pieces: number; w: number; h: number; openFont: boolean;
}

const KEY = "cnc_craft_namegen";
const DEF: NameOptions = {
  text: "Andreas", font: "Pacifico", bold: false, height: 25, spacing: 0, connect: "baseline", bar: 4, outline: 2.5,
  inner: "engrave", syms: [{ id: "heart", a: 1, x: -0.06, y: 0, s: 1, r: 0 }], hanger: "none", holeD: 4,
  score: true, thicken: 0, width: 0, own: []
};

// ---------- kleine Flächen-Helfer (mm) ----------
const ring = (pts: Pt[]): Ring => pts.map(p => [p.x, p.y] as [number, number]);
const diff = (a: MultiPolygon, b: MultiPolygon): MultiPolygon => (a.length && b.length ? polygonClipping.difference(a, b) : a);
const disk = (cx: number, cy: number, r: number): MultiPolygon => [[ring(makeEllipsePoints(cx, cy, r, r))]];
const box = (x0: number, y0: number, x1: number, y1: number, r = 0): MultiPolygon => [[ring(makeRectPoints(x0, y0, x1, y1, r))]];

/** nur die Außenkonturen (Innenräume gefüllt) */
const solid = (m: MultiPolygon): MultiPolygon => union(m.filter(p => p[0]).map(p => [[p[0]]] as MultiPolygon));

/** Winzige Löcher füllen (Zwickel, wo runde Buchstaben auf die Grundlinie treffen) – zu klein zum Schneiden */
function dropPinholes(m: MultiPolygon, minArea: number): MultiPolygon {
  const area = (r: Ring) => { let a = 0; for (let i = 0, j = r.length - 1; i < r.length; j = i++) a += r[j][0] * r[i][1] - r[i][0] * r[j][1]; return Math.abs(a / 2); };
  return m.map(p => [p[0], ...p.slice(1).filter(h => area(h) >= minArea)]);
}

/** Text-Konturen (Gerade/Ungerade) als Fläche */
function textRegion(tr: TracedText): MultiPolygon {
  const rings: Polygon[] = tr.loops.filter((l, i) => l.length >= 3 && tr.closed?.[i] !== false).map(l => [ring(l)]);
  if (!rings.length) return [];
  return rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1));
}

/** Grundlinie der Schrift: Median der Unterkanten der Buchstaben (Unterlängen wie g, y zählen kaum) */
function baselineOf(m: MultiPolygon): number {
  const ys = m.map(p => Math.min(...(p[0] || []).map(q => q[1]))).filter(Number.isFinite).sort((a, b) => a - b);
  return ys.length ? ys[Math.floor(ys.length / 2)] : 0;
}

/** Fläche auf Höhe h bringen, unten links bei (x, y) */
function fit(m: MultiPolygon, x: number, y: number, h: number): MultiPolygon {
  const b = bounds(m), k = h / Math.max(1e-6, b.y1 - b.y0);
  return m.map(poly => poly.map(r => r.map(([px, py]) => [x + (px - b.x0) * k, y + (py - b.y0) * k] as [number, number])));
}
const xorAll = (rings: Polygon[]): MultiPolygon => rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1));

/**
 * Symbol als Fläche mit Höhe h, unten links bei (x, y): Form aus der Bibliothek bzw. nameIcons.ts
 * (SVG-Pfad im 100er-Feld, y nach unten) oder „own“ = eigenes SVG
 */
function libShape(id: string, x: number, y: number, h: number, own: XY[][] = []): MultiPolygon {
  if (id === "own") return own.length ? fit(xorAll(own.map(r => [r])), x, y, h) : [];
  const raw = symbolArea(id);
  return raw.length ? fit(raw, x, y, h) : [];
}

/** Symbol aus der Bibliothek als Fläche im 100er-Feld (y nach oben), abgetastet über den SVG-Pfad – braucht den Browser */
function symbolArea(id: string): MultiPolygon {
  const s = SHAPES.find(q => q.id === id) || NAME_ICONS.find(q => q.id === id);
  if (!s) return [];
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("style", "position:absolute;left:-9999px;width:0;height:0;");
  document.body.appendChild(svg);
  const rings: Polygon[] = [];
  try {
    for (const sub of s.d.split(/(?=M)/).map(q => q.trim()).filter(Boolean)) {
      const p = document.createElementNS("http://www.w3.org/2000/svg", "path");
      p.setAttribute("d", sub);
      svg.appendChild(p);
      const L = p.getTotalLength();
      const n = Math.max(24, Math.min(600, Math.ceil(L)));
      const pts: [number, number][] = [];
      for (let i = 0; i < n; i++) { const q = p.getPointAtLength((i / n) * L); pts.push([q.x, -q.y]); }
      if (pts.length >= 3) rings.push([pts]);
    }
  } finally { svg.remove(); }
  return rings.length ? xorAll(rings) : [];
}

/** Umriss eines Symbols im 100er-Feld (für die Bilder im Raster) */
export const symbolPath = (id: string) => (SHAPES.find(q => q.id === id) || NAME_ICONS.find(q => q.id === id))?.d || "";

/** Anzahl zusammenhängender Teile (Fläche mit ihren Löchern = ein Teil) */
const countPieces = (m: MultiPolygon) => m.filter(p => p[0] && p[0].length >= 3).length;

/** Schriftzug bauen; mit fertiger Breite: zweimal rechnen (Höhe anpassen) und das Ergebnis genau skalieren */
export async function buildName(o: NameOptions): Promise<NameResult> {
  const r1 = await buildAt(o);
  if (!(o.width > 0) || !(r1.w > 0)) return r1;
  const k1 = o.width / r1.w;
  const r = await buildAt({ ...o, height: o.height * k1, spacing: o.spacing * k1 });
  if (!(r.w > 0)) return r;
  const k = o.width / r.w;
  return {
    ...r, cut: scaleArea(r.cut, k), engrave: scaleArea(r.engrave, k), top: scaleArea(r.top, k), lines: scaleLines(r.lines, k),
    syms: r.syms.map(m => scaleArea(m, k)), origin: [r.origin[0] * k, r.origin[1] * k], originR: r.originR * k, unit: r.unit * k, w: r.w * k, h: r.h * k
  };
}

const glyphCache = new Map<string, MultiPolygon[]>();

async function buildAt(o: NameOptions): Promise<NameResult> {
  const tp: TextParams = {
    text: o.text.replace(/\s*\n\s*/g, " ").trim() || " ", font: o.font, heightMm: o.height, bold: o.bold, italic: false,
    align: "left", lineSpacing: 170, letterSpacing: o.spacing
  };
  // Ritzlinien/Fettung brauchen jeden Buchstaben einzeln (Einzellinien-Schrift: null → wie bisher)
  let glyphs: MultiPolygon[] = [];
  if (o.score || o.thicken > 0) {
    // Zwischenspeicher: beim Ziehen eines Symbols ändert sich die Schrift nicht
    const key = JSON.stringify([tp, o.thicken]);
    const hit = glyphCache.get(key);
    if (hit) glyphs = hit;
    else {
      const g = await traceGlyphsWithFont(tp);
      if (g) glyphs = g.map(textRegion).filter(m => m.length).map(m => (o.thicken > 0 ? grow(m, o.thicken, true) : m));
      glyphCache.set(key, glyphs);
      if (glyphCache.size > 6) glyphCache.delete(glyphCache.keys().next().value!);
    }
  }
  let letters: MultiPolygon, openFont = false;
  if (glyphs.length) letters = union(glyphs);
  else {
    const traced = (await traceTextWithFont(tp)).traced;
    openFont = !!traced.closed?.some(c => !c);
    letters = textRegion(traced);
    if (letters.length > 1) letters = union([letters]);
    if (o.thicken > 0 && !openFont) letters = grow(letters, o.thicken, true);
  }
  const empty: NameResult = { cut: [], engrave: [], top: [], syms: [], origin: [0, 0], originR: 0, unit: 1, lines: [], linesTop: false, pieces: 0, w: 0, h: 0, openFont };
  if (!letters.length) return empty;
  const lb = bounds(letters), base = baselineOf(letters);
  let engrave: MultiPolygon = [], top: MultiPolygon = [];
  let scores: ScoreLine[] = [], lines: ScoreLine[] = [];
  let hole: MultiPolygon = [];
  const H = o.height;

  // Symbole liegen über den Buchstaben (ihre Kanten werden zu Ritzlinien, wo sie den Namen überdecken)
  const symAreas = (o.syms || []).map(q => rotateArea(libShape(q.id, (q.a ? lb.x1 : lb.x0) + q.x * H, base + q.y * H, Math.max(0.1, q.s) * H, o.own), q.r));
  const parts: MultiPolygon[] = [letters, ...symAreas];
  const sb = bounds(union(parts));
  const x0 = sb.x0, x1 = sb.x1;
  if (o.score && glyphs.length) scores = overlapScores([...glyphs, ...symAreas]);
  if (o.connect === "baseline") {
    const bh = Math.max(0.5, o.bar);
    parts.push(box(x0 + bh / 2, base - bh * 0.6, x1 - bh / 2, base + bh * 0.4, bh / 2));
  }
  let shape = dropPinholes(union(parts), Math.max(1, (H * 0.08) ** 2));
  if (o.connect === "outline") {
    engrave = o.inner === "engrave" ? shape : [];
    if (o.inner === "layer") top = shape;
    if (o.inner === "score") lines = [...outlineLines(shape), ...scores];
    else if (o.inner === "layer") lines = scores;
    const outer = solid(grow(shape, Math.max(0.3, o.outline)));
    shape = o.inner === "cut" ? diff(outer, solid(shape)) : outer;
  } else lines = scores;
  // Aufhänger
  const b = bounds(shape), rIn = Math.max(0.5, o.holeD / 2), rOut = rIn + Math.max(1.5, H * 0.08);
  const midY = (base + H * 0.5);
  if (o.hanger === "ringLeft") {
    const cx = b.x0 - rOut + rOut * 0.45;
    shape = union([shape, disk(cx, midY, rOut)]); hole = disk(cx, midY, rIn);
  } else if (o.hanger === "ringTop") {
    // am höchsten Punkt des Schriftzugs (z. B. Oberlänge vom d), sonst hinge der Ring in der Luft
    let hi: [number, number] = [(b.x0 + b.x1) / 2, b.y1];
    for (const poly of shape) for (const q of poly[0] || []) if (q[1] > hi[1] - 1e-9) hi = q;
    const cx = hi[0], cy = hi[1] + rOut - rOut * 0.45;
    shape = union([shape, disk(cx, cy, rOut)]); hole = disk(cx, cy, rIn);
  } else if (o.hanger === "hole") {
    // Loch im ersten Stück Material links (beim Umriss bzw. im vorderen Symbol): wo eine waagerechte Linie
    // durch die Mitte zuerst aufs Material trifft, plus Rand
    let xIn = Infinity;
    for (const poly of shape) for (const rg of poly) for (let i = 0, j = rg.length - 1; i < rg.length; j = i++) {
      const [ax, ay] = rg[j], [bx, by] = rg[i];
      if ((ay > midY) !== (by > midY)) { const x = ax + ((midY - ay) * (bx - ax)) / (by - ay); xIn = Math.min(xIn, x); }
    }
    hole = disk((isFinite(xIn) ? xIn : b.x0) + rOut, midY, rIn);
  }
  const cut = diff(shape, hole);
  engrave = diff(engrave, hole);
  top = diff(top, hole);
  const linesTop = !!top.length;
  lines = clipLines(lines, linesTop ? top : cut, 0.2);
  const all = bounds(union([cut, engrave, top]));
  return { cut, engrave, top, syms: symAreas, origin: [lb.x0, base], originR: lb.x1, unit: H, lines, linesTop, pieces: countPieces(cut), w: all.x1 - all.x0, h: all.y1 - all.y0, openFont };
}

/** SVG-Text → geschlossene Konturen (mm, y nach oben), höchstens 400 Punkte je Kontur */
function svgRings(text: string): XY[][] {
  const res = parseSvg(text);
  const rings: XY[][] = res.paths.filter(p => p.closed && p.pts.length >= 3).map(p => p.pts.map(q => [q.x, q.y] as XY));
  for (const c of res.circles) rings.push(Array.from({ length: 48 }, (_, i) => [c.cx + c.r * Math.cos((i / 48) * Math.PI * 2), c.cy + c.r * Math.sin((i / 48) * Math.PI * 2)] as XY));
  return rings.slice(0, 200).map(r => { const k = Math.ceil(r.length / 400); return k > 1 ? r.filter((_, i) => i % k === 0) : r; });
}

// =====================================================================
// FENSTER
// =====================================================================

function load(): NameOptions {
  try {
    const raw = JSON.parse(loadSettings(KEY) || "{}");
    // ältere Fassung: ein Symbol vorn und eins hinten
    if (!Array.isArray(raw.syms) && (raw.front !== undefined || raw.back !== undefined)) {
      raw.syms = [];
      if (raw.front) raw.syms.push({ id: raw.front, a: 0, x: -1, y: 0, s: 1, r: 0 });
      if (raw.back) raw.syms.push({ id: raw.back, a: 1, x: -0.06, y: 0, s: 1, r: 0 });
    }
    // ältere Fassung: Vorlagen Kugel/Stern (jetzt im Weihnachtsschmuck-Generator) → normaler Schriftzug
    delete raw.template;
    const o = { ...DEF, ...matchDefaults(DEF, raw) };
    o.own = o.own.filter((r: any) => Array.isArray(r)).map((r: any[]) => r.filter(q => Array.isArray(q) && Number.isFinite(q[0]) && Number.isFinite(q[1])));
    o.syms = (Array.isArray(o.syms) ? o.syms : []).filter((q: any) => q && typeof q.id === "string")
      .map((q: any) => ({ id: q.id, a: q.a ? 1 : 0, x: +q.x || 0, y: +q.y || 0, s: +q.s || 1, r: +q.r || 0 }));
    return o;
  } catch { return { ...DEF }; }
}

/** Texte für das Rust-Fenster */
function rustTexts(): Record<string, string> {
  const out: Record<string, string> = Object.fromEntries([...keysWithPrefix("ng."), "ngen.title", "text.font", "text.bold", "dlg.cancel"].map(k => [k, t(k)]));
  out._icon = icon("nameGen", 20);
  return out;
}

/** Werte merken, Schriftzug aufs Bett, melden – für beide Fenster */
function insertName(o: NameOptions, r: Pick<NameResult, "cut" | "engrave" | "top" | "lines" | "linesTop" | "w" | "h">, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, o);
  placeName(r, o);
  log(t(r.top.length ? "ng.doneLayer" : "ng.done", { w: r.w.toFixed(1), h: r.h.toFixed(1) }));
  done();
}

export function openNameGenerator(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/name.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    // Schrift, Symbol-Pfade, eigenes SVG und die Mausposition bleiben beim Fenster
    const host = {
      traceGlyphs: (tp: string, cb: (json: string) => void) => {
        void traceGlyphsWithFont(JSON.parse(tp)).then(g => cb(JSON.stringify(g ? g.map(textRegion) : null)), () => cb("null"));
      },
      traceText: (tp: string, cb: (json: string) => void) => {
        void traceTextWithFont(JSON.parse(tp)).then(r => cb(JSON.stringify({ area: textRegion(r.traced), openFont: !!r.traced.closed?.some(c => !c) })), () => cb("{}"));
      },
      symbolArea: (id: string) => JSON.stringify(symbolArea(id)),
      pickOwn: (cb: (json: string) => void) => {
        const inp = document.createElement("input");
        inp.type = "file";
        inp.accept = ".svg,image/svg+xml";
        inp.onchange = async () => {
          const f = inp.files?.[0];
          if (!f) return;
          let own: XY[][] = [];
          try { own = svgRings(await f.text()); } catch { own = []; }
          if (!own.length) log(t("ng.ownNone"));
          cb(JSON.stringify(own));
        };
        inp.click();
      },
      svgPoint: (svg: SVGSVGElement, x: number, y: number) => { const p = new DOMPoint(x, y).matrixTransform(svg.getScreenCTM()?.inverse()); return [p.x, p.y]; },
      fontPicker: (el: HTMLElement, font: string, cb: (f: string) => void) => { createFontPicker(el, font, cb); },
    };
    const tiles = [...NAME_ICONS.map(s => ({ id: s.id, label: t("ng.ic." + s.id) })), ...NAME_SYMBOLS.map(s => ({ id: s, label: t("sl." + s) }))]
      .map(q => ({ ...q, d: symbolPath(q.id) }));
    ui!.open_name_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), JSON.stringify({ tiles, ownLabel: t("ng.ownSym") }), host, (json: string) => {
      const { o, r } = JSON.parse(json) as { o: NameOptions; r: Pick<NameResult, "cut" | "engrave" | "top" | "lines" | "linesTop" | "w" | "h"> };
      insertName(o, r, log, done);
    });
  }));
}

/**
 * Ergebnis als eine Gruppe in die Bettmitte: Schnitt (stärkste Linien-Ebene / außen+innen), Gravur (Füll-Ebene / Tasche).
 * „Eigenes Teil“: Rückplatte und Schriftzug als zwei Gruppen, der Schriftzug 8 mm über der Rückplatte
 * (meist aus anderem Material – dann einfach aufs zweite Bett schieben).
 */
function placeName(r: Pick<NameResult, "cut" | "engrave" | "top" | "lines" | "linesTop">, o: NameOptions) {
  const st = app();
  const bed = bedSizeMm();
  const b = bounds(union([r.cut, r.engrave, r.top]));
  const lift = r.top.length ? (b.y1 - b.y0 + 8) / 2 : 0;
  const dx = bed.w / 2 - (b.x0 + b.x1) / 2, dy = bed.h / 2 - (b.y0 + b.y1) / 2 - lift;
  const px = (m: MultiPolygon, up = 0): MultiPolygon => m.map(p => p.map(rg => rg.map(([x, y]) => [(x + dx) * MM_TO_PIXEL, (y + dy + up) * MM_TO_PIXEL] as [number, number])));
  const layers = getLayers();
  const cutL = layers.filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const engL = layers.find(l => l.mode === "fill");
  const groupId = "name-" + newId();
  const cut = toShapes(px(r.cut), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source: o.text.slice(0, 40) }));
  const eng = toShapes(px(r.engrave), engL ? { laserLayerId: engL.id } : {})
    .map(s => ({ ...s, groupId, millingMode: "pocket", millingDepth: -0.5, source: o.text.slice(0, 40) }));
  const topId = "name-" + newId();
  const top = toShapes(px(r.top, 2 * lift), cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId: topId, source: o.text.slice(0, 40) }));
  // Gravurlinien: schwächste Linien-Ebene (wie „Verbinden + anritzen“), an der Fräse flach graviert
  const mark = layers.filter(l => l.mode === "line").sort((a, c) => a.power - c.power)[0];
  const lines = r.lines.map(l => createPolyline(l.pts.map(([x, y]) => ({ x: (x + dx) * MM_TO_PIXEL, y: (y + dy + (r.linesTop ? 2 * lift : 0)) * MM_TO_PIXEL })),
    l.closed, "on-line", { ...(mark ? { laserLayerId: mark.id } : {}), millingDepth: -0.3, isScore: true, groupId: r.linesTop ? topId : groupId, source: o.text.slice(0, 40) }));
  const made = [...cut, ...eng, ...top, ...lines];
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
