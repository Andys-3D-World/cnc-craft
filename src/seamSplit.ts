/**
 * GROSSES TEIL IN STÜCKE TEILEN (Fugen mit Verbindung) – nur Geometrie, ohne Oberfläche (Tests: `npm test`)
 *
 * Ein Teil, das größer ist als die Maschine, wird an Fugen in Stücke geteilt, die einzeln aufs Bett passen und
 * danach zusammengesteckt und verleimt werden. Fugen laufen gerade über die ganze Zeichnung, senkrecht ("x": bei
 * x = pos) oder waagerecht ("y": bei y = pos). Zwischen den Fugen liegen die Stücke wie in einer Tabelle:
 * Spalte = Buchstabe (links A), Reihe = Zahl (oben 1) → A1, B1, A2 …
 *
 * DIE TRENNLINIE einer Fuge besteht nur aus Geraden und Kreisbögen, die glatt ineinander übergehen, und kein Bogen
 * ist enger als der Fräser-Radius. Jedes Stück endet um das Spiel (je Seite) vor dieser Linie – als echte Parallele:
 * Gerade bleibt Gerade, Bogen bleibt Bogen mit Radius ± Spiel. Daraus folgt beides, was zählt:
 *   - der Fräser kann jede Innenrundung beider Stücke wirklich schneiden (keine Dogbone-Löcher in der Sichtfläche),
 *   - der Spalt zwischen den Stücken ist überall genau 2 × Spiel.
 * Verbindungen: "puzzle" (Noppe mit rundem Kopf an einem schmaleren Hals – hält auch auf Zug),
 *               "finger" (rechteckige Finger mit runden Ecken – richten nur aus), "butt" (stumpf, ohne Spiel).
 * Eine Verbindung sitzt nur dort, wo auf beiden Seiten genug Material ist: nicht in Löchern, nicht an dünnen
 * Stellen, nicht an Kreuzungen zweier Fugen. Was nicht passt, wird weggelassen und gemeldet.
 *
 * DIE STÜCKE: Als Teil gilt die Fläche aller geschlossenen Konturen „Außen/Innen“, die so tief gehen wie die tiefste
 * Außenkontur (= ausschneiden). Stück = Teil ∩ Zelle. Alles andere wird dem Stück zugeordnet, in dem es liegt:
 *   - liegt eine Form ganz in einer Zelle, kommt sie unverändert mit (Kreis bleibt Kreis, weitere Bearbeitungen bleiben);
 *   - geschlossene Formen über einer Fuge (Tasche, V-Carve, flache Kontur, Gravur-Kontur) werden als Fläche geteilt
 *     und reichen etwa einen Fräser-Ø (Gravur: Radius) über das Stück hinaus – die Fräser-Mitte läuft also einen Radius
 *     über die Fuge, an der Fuge bleibt nichts stehen. Das Stück daneben fräst seinen Teil genauso;
 *   - offene Linien werden einen Fräser-Radius hinter der Fuge abgeschnitten;
 *   - Bohrungen und Gewinde, die eine Fuge trifft, gibt es in keinem Stück (halbe Löcher am Rand verlaufen) → Meldung;
 *     Fasen an geteilten Konturen ebenso (sie würden auch die Fuge anfasen).
 *
 * LASER UND PLASMA (kind "laser" / "plasma") schneiden mit einem Schnittspalt statt mit einem Fräser:
 *   - Umriss des Teils sind die geschlossenen Formen, die durchschneiden (`beam(s).cut`): beim Laser die Formen der
 *     gewählten Schneid-Ebenen, beim Plasma alle geschlossenen Formen außer „auf Linie“. Tiefen gibt es dort nicht.
 *   - Der Spalt nimmt an beiden Stücken Material weg. Plasma gleicht ihn im G-Code selbst aus (plasmaCam.ts versetzt
 *     um den halben Spalt) – das Stück wird gezeichnet, wie es fertig sein soll. Der Laser fährt genau auf der Linie:
 *     dort wird die Fugenkante jedes Stücks um den halben Spalt weiter gezeichnet (Spiel − Spalt/2 von der Trennlinie,
 *     die gezeichneten Stücke überlappen also, wenn das Spiel kleiner ist als der halbe Spalt). Nach dem Schneiden
 *     liegt die Kante in beiden Fällen um das Spiel vor der Trennlinie, der Spalt zwischen den Stücken ist 2 × Spiel.
 *   - Rundungen: der Spalt-Ø gilt wie ein Fräser-Ø (der Brenner muss in jede Mulde kommen), Plasma bekommt größere.
 *   - Gefüllte Gravur-Flächen werden an der Stück-Kante abgeschnitten, Linien ebenso; gerade liegende Bilder werden
 *     auf den Rahmen des Stücks zugeschnitten (`cropMm`, das Zuschneiden selbst macht splitJob.ts).
 *
 * Einheiten: Formen kommen in Welt-Pixeln (shapeTransform.ts), gerechnet wird in mm, Y nach oben.
 */
import { fluteFits, fluteSettings } from "./fluting.ts";
import type { MultiPolygon, Ring } from "polygon-clipping";
import { type XY } from "./joints.ts";
import { shapeToPaths, shapeBounds, createPolyline, cloneShape, newId, translateShape, MM_TO_PIXEL } from "./shapeTransform.ts";
import { extraOps, chamferSide } from "./ops.ts";
import { rustNowIfKnown } from "./wasm/rustNow.ts";

export type SeamAxis = "x" | "y";
/** Womit geschnitten wird: Fräser (Radius), Laser (Spalt, fährt auf der Linie) oder Plasma (Spalt, G-Code gleicht aus) */
export type SplitKind = "mill" | "laser" | "plasma";
export type SeamJoint = "puzzle" | "finger" | "butt";
export const SEAM_JOINTS: SeamJoint[] = ["puzzle", "finger", "butt"];

export interface Seam {
  axis: SeamAxis;      // "x" = senkrechte Fuge bei x = pos, "y" = waagerechte Fuge bei y = pos
  pos: number;         // mm, in den Koordinaten der Zeichnung
  joint: SeamJoint;
  size: number;        // Noppe: Kopf-Ø, Finger: Breite (mm)
  depth: number;       // Finger: wie weit sie ineinandergreifen (mm)
  count: number;       // Verbindungen je Material-Strecke, 0 = automatisch
  spacing: number;     // Noppen: Abstand Mitte–Mitte bei automatischer Anzahl (mm)
  clearance: number;   // Spiel je Seite (mm) – der Spalt zwischen zwei Stücken ist das Doppelte
  alternate: boolean;  // Noppen abwechselnd nach beiden Seiten
}

export interface SplitSetup {
  id: string;          // Kennung: die Stück-Betten gehören zu dieser Aufteilung
  seams: Seam[];
  made?: string;       // Fingerabdruck von Zeichnung + Fugen, als die Stücke zuletzt erzeugt wurden
  /** nur Laser: Ebenen, deren geschlossene Formen der Umriss des Teils sind (fehlt = automatisch die kräftigste) */
  cutLayers?: string[];
}

export const MAX_SEAMS = 12; // je Richtung
const PX = MM_TO_PIXEL;
/** Spiel je Seite, mit dem eine neue Fuge beginnt: Plasma-Kanten sind rauer und schräg, Laser-Kanten fast glatt */
export const DEFAULT_CLEARANCE: Record<SplitKind, number> = { mill: 0.1, laser: 0.05, plasma: 0.3 };

export function defaultSeam(axis: SeamAxis = "x", pos = 0, kind: SplitKind = "mill"): Seam {
  return { axis, pos, joint: "puzzle", size: 24, depth: 12, count: 0, spacing: 120, clearance: DEFAULT_CLEARANCE[kind], alternate: true };
}

const num = (v: any, d: number, lo: number, hi: number) => { const n = Number(v); return Number.isFinite(n) ? Math.max(lo, Math.min(hi, n)) : d; };

/** Fuge aus einer Projektdatei bereinigen */
export function cleanSeam(raw: any): Seam | null {
  if (!raw || (raw.axis !== "x" && raw.axis !== "y") || !Number.isFinite(Number(raw.pos))) return null;
  const d = defaultSeam();
  return {
    axis: raw.axis, pos: Number(raw.pos),
    joint: SEAM_JOINTS.includes(raw.joint) ? raw.joint : d.joint,
    size: num(raw.size, d.size, 1, 500), depth: num(raw.depth, d.depth, 0.5, 250),
    count: Math.round(num(raw.count, 0, 0, 200)), spacing: num(raw.spacing, d.spacing, 2, 5000),
    clearance: num(raw.clearance, d.clearance, 0, 5), alternate: raw.alternate !== false,
  };
}

/** Aufteilung aus einer Projektdatei bereinigen (null = keine) */
export function cleanSplit(raw: any): SplitSetup | null {
  if (!raw || !Array.isArray(raw.seams)) return null;
  const seams = raw.seams.map(cleanSeam).filter((s: Seam | null): s is Seam => !!s);
  const keep: Seam[] = [];
  for (const ax of ["x", "y"] as SeamAxis[]) keep.push(...seams.filter((s: Seam) => s.axis === ax).slice(0, MAX_SEAMS));
  const id = typeof raw.id === "string" && /^[\w-]{1,40}$/.test(raw.id) ? raw.id : newId();
  // Ebenen-Kennungen landen in HTML-Attributen: nur harmlose Zeichen (wie laserLayers.ts sie vergibt)
  const cut = Array.isArray(raw.cutLayers) ? [...new Set<string>(raw.cutLayers.filter((x: any) => typeof x === "string" && /^[A-Za-z0-9_.-]{1,64}$/.test(x)))].slice(0, 40) : [];
  return { id, seams: keep, ...(typeof raw.made === "string" ? { made: raw.made.slice(0, 40) } : {}), ...(cut.length ? { cutLayers: cut } : {}) };
}

export const cloneSplit = (s: SplitSetup): SplitSetup => ({ ...s, seams: s.seams.map(m => ({ ...m })), ...(s.cutLayers ? { cutLayers: [...s.cutLayers] } : {}) });

/** Name eines Stücks: Spalte als Buchstabe (links A), Reihe als Zahl (oben 1) */
export function pieceName(col: number, row: number): string {
  let s = "", c = col;
  do { s = String.fromCharCode(65 + (c % 26)) + s; c = Math.floor(c / 26) - 1; } while (c >= 0);
  return s + (row + 1);
}

// =====================================================================
// FORM DER VERBINDUNG
// =====================================================================

export type IssueCode =
  | "noOutline"     // keine ausgeschnittene Außenkontur gefunden
  | "noOutlineLaser"  // Laser: keine geschlossene Form auf einer Ebene, die eine Linie schneidet
  | "noOutlinePlasma" // Plasma: keine geschlossene Form mit „Außen“ oder „Innen“
  | "kerf0"         // Laser: Schnittspalt nicht gemessen → die Fuge wird um einen Spalt weiter
  | "flute" | "fillLine"      // Laser: n Flächen „Füllen + Linie“ über einer Fuge – ihre Linie läuft auch an der Fuge entlang
  | "imageCut"      // Laser: n Bilder am Rahmen der Stücke zugeschnitten
  | "knobSmall"     // Noppe zu klein für den Fräser (v = kleinster Kopf-Ø)
  | "fingerSmall"   // Finger zu schmal für den Fräser (v = kleinste Breite)
  | "fingerShallow" // Finger zu flach (v = kleinste Tiefe)
  | "clearBig"      // Spiel zu groß für diese Verbindung (v = größtes Spiel)
  | "close"         // zwei Fugen liegen zu dicht beieinander (v = kleinster Abstand)
  | "outside"       // Fuge liegt neben dem Teil
  | "shortSpan"     // Material-Strecke zu kurz für eine Verbindung → dort stumpf (n Strecken, v = kürzeste)
  | "noRoom"        // Verbindungen weggelassen, weil ein Loch oder der Rand zu nah ist (n)
  | "hole"          // die Fuge läuft durch n Ausschnitte
  | "plain"         // auf der ganzen Fuge hat keine Verbindung Platz
  | "fragments"     // ein Stück besteht aus n losen Teilen
  | "sliver"        // ein Stück hat einen sehr schmalen Rest (w × h)
  | "flute"         // n Flöten liegen über einer Fuge: an der Fuge volle Tiefe
  | "drill"         // n Bohrungen/Gewinde liegen auf einer Fuge und fehlen in den Stücken (x, y = erste)
  | "chamfer"       // n Fasen an geteilten Konturen weggelassen
  | "image"         // n Bilder liegen über einer Fuge und bleiben ganz in einem Stück
  | "island"        // in einem Stück konnte eine Insel einer Tasche nicht sicher zugeordnet werden
  | "noFit"         // ein Stück passt nicht aufs Bett (w × h)
  | "geometry";     // die Flächen ließen sich nicht sicher berechnen (Fuge etwas verschieben)

export interface Issue {
  code: IssueCode; level: "error" | "warn";
  seam?: number;    // Nummer in setup.seams (0-basiert)
  piece?: string;
  n?: number; v?: number; w?: number; h?: number; x?: number; y?: number;
}

/** Maße einer Verbindung für einen Fräser-Ø. reach = wie weit sie über die Fugenlinie ragt (ohne Spiel) */
export interface Profile {
  joint: SeamJoint;
  c: number;       // Spiel je Seite, das wirklich gilt (stumpf: 0)
  rho: number;     // Radius der Rundungen
  R: number; w: number; h: number; // Noppe: Kopf-Radius, halbe Fußbreite, Abstand Kopf-Mitte von der Fuge
  halfW: number;   // Noppe: halbe Breite des Platzes entlang der Fuge
  F: number; D: number; // Finger: Breite, Tiefe
  reach: number;
  minPitch: number; // Noppen: kleinster Abstand Mitte–Mitte
  errors: Issue[];
}

/** Eine Verbindung auf der Fuge: Noppe (Mitte m, dir +1 = ragt zur Seite B) oder Finger-Reihe (ab s, n Finger) */
export type Feature = { kind: "knob"; m: number; dir: 1 | -1 } | { kind: "run"; s: number; n: number };

const ringArea = (r: Ring) => { let a = 0; for (let i = 0, j = r.length - 1; i < r.length; j = i++) a += r[j][0] * r[i][1] - r[i][0] * r[j][1]; return a / 2; };
export const areaOf = (m: MultiPolygon) => m.reduce((s, poly) => s + poly.reduce((t, r, i) => t + (i ? -1 : 1) * Math.abs(ringArea(r)), 0), 0);
export interface Box { minX: number; minY: number; maxX: number; maxY: number }
const apart = (a: Box, b: Box, pad = 0) => a.maxX < b.minX - pad || a.minX > b.maxX + pad || a.maxY < b.minY - pad || a.minY > b.maxY + pad;

function inRing(r: Ring, x: number, y: number): boolean {
  let inside = false;
  for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
    const xi = r[i][0], yi = r[i][1], xj = r[j][0], yj = r[j][1];
    if ((yi > y) !== (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}
/** Punkt in der Fläche (Löcher zählen nicht dazu) */
export function inArea(m: MultiPolygon, x: number, y: number): boolean {
  for (const poly of m) if (inRing(poly[0], x, y) && !poly.slice(1).some(h => inRing(h, x, y))) return true;
  return false;
}

/** offene Linie auf eine Fläche zuschneiden → Stücke, die in der Fläche liegen */
export function clipLine(pts: XY[], m: MultiPolygon): XY[][] {
  const edges: [XY, XY, Box][] = [];
  for (const poly of m) for (const r of poly) for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
    const a = r[j] as XY, b = r[i] as XY;
    edges.push([a, b, { minX: Math.min(a[0], b[0]), maxX: Math.max(a[0], b[0]), minY: Math.min(a[1], b[1]), maxY: Math.max(a[1], b[1]) }]);
  }
  const out: XY[][] = [];
  let cur: XY[] = [];
  const end = () => { if (cur.length >= 2) out.push(cur); cur = []; };
  for (let i = 1; i < pts.length; i++) {
    const a = pts[i - 1], b = pts[i], rx = b[0] - a[0], ry = b[1] - a[1];
    if (Math.hypot(rx, ry) < 1e-12) continue;
    const sb = { minX: Math.min(a[0], b[0]), maxX: Math.max(a[0], b[0]), minY: Math.min(a[1], b[1]), maxY: Math.max(a[1], b[1]) };
    const ts = [0, 1];
    for (const [c, e, eb] of edges) {
      if (apart(sb, eb)) continue;
      const sx = e[0] - c[0], sy = e[1] - c[1], den = rx * sy - ry * sx;
      if (Math.abs(den) < 1e-14) continue;
      const t = ((c[0] - a[0]) * sy - (c[1] - a[1]) * sx) / den, w = ((c[0] - a[0]) * ry - (c[1] - a[1]) * rx) / den;
      if (t > 1e-9 && t < 1 - 1e-9 && w >= 0 && w <= 1) ts.push(t);
    }
    ts.sort((x, y) => x - y);
    for (let k = 1; k < ts.length; k++) {
      if (ts[k] - ts[k - 1] < 1e-12) continue;
      const tm = (ts[k] + ts[k - 1]) / 2;
      const p: XY = [a[0] + rx * ts[k - 1], a[1] + ry * ts[k - 1]], q: XY = [a[0] + rx * ts[k], a[1] + ry * ts[k]];
      if (inArea(m, a[0] + rx * tm, a[1] + ry * tm)) {
        const l = cur[cur.length - 1];
        if (!l || Math.hypot(l[0] - p[0], l[1] - p[1]) > 1e-7) { end(); cur.push(p); }
        cur.push(q);
      } else end();
    }
  }
  end();
  return out;
}

// =====================================================================
// FUGE AUSLEGEN: wo ist Material, wo passt eine Verbindung hin
// =====================================================================

export interface SeamLayout {
  seam: Seam; index: number; profile: Profile; feats: Feature[];
  reachA: number; reachB: number; // wie weit Verbindungen wirklich zur Seite A / B ragen (ohne Spiel)
  line: XY[];                     // Trennlinie in mm (Zeichnung), nur für Anzeige und Einrichteblatt
}

/** Wie Laser oder Plasma eine Form bearbeiten */
export interface BeamInfo {
  cut: boolean;     // schneidet durch → geschlossene Formen damit sind der Umriss des Teils
  fill: boolean;    // gefüllte Gravur (Laser): geschlossene Formen werden als Fläche geteilt
  line: boolean;    // die Linie wird abgefahren
  kerf: number;     // Schnittspalt in mm (0 = nicht bekannt)
  margin: number;   // Platz, den die Bahn außerhalb der Kontur braucht (Anfahrbahn, halber Spalt) in mm
}

export interface SplitOptions {
  bed: { w: number; h: number };  // Arbeitsbereich in mm
  /** wirksamer Schneid-Radius (mm) für eine Bearbeitung – 0 = Laser/Plasma */
  radiusOf: (v: { mode: string; toolId?: string; depth: number }) => number;
  /** Tiefe für Formen ohne eigene Tiefe (wie das Eingabefeld der Fräse) */
  fallbackDepth?: number;
  /** womit geschnitten wird (fehlt = Fräse) */
  kind?: SplitKind;
  /** Laser/Plasma: wie eine Form bearbeitet wird (null = gar nicht) – nötig, wenn kind nicht "mill" ist */
  beam?: (s: any) => BeamInfo | null;
}

export interface Piece {
  name: string; col: number; row: number;
  region: MultiPolygon;   // Fläche des Stücks in mm (Zeichnung)
  shapes: any[];          // Formen des Stücks in Welt-Pixeln, an ihrem Platz in der Zeichnung (Bilder mit `cropMm` sind noch nicht zugeschnitten)
  extent: Box | null;     // Platz, den das Stück beim Schneiden braucht (mit Fräserbahn bzw. Anfahrbahn), mm
  fits: boolean;
}

export interface SplitResult {
  pieces: Piece[];
  cols: number; rows: number;
  seams: SeamLayout[];
  issues: Issue[];
  part: MultiPolygon;     // das ganze Teil (mm)
  bounds: Box | null;     // Rahmen des Teils (mm)
  toolDia: number;        // Fräser-Ø, mit dem die Stücke ausgeschnitten werden – Laser/Plasma: der Schnittspalt
  kind: SplitKind;
  /** Laser: so weit ist jede Fugenkante weiter gezeichnet, damit der Schnittspalt ausgeglichen ist (sonst 0) */
  kerfShift: number;
  ok: boolean;            // keine Fehler → Stücke dürfen erzeugt werden
}

/** eine Bearbeitung einer Form (die Form selbst oder eine weitere aus shape.ops) */
interface Virt { src: any; op: number; mode: string; out?: string; toolId?: string; depth: number; finishAllow?: number; millDir?: any; extra?: Record<string, any> }

function virtuals(s: any, fallback: number): Virt[] {
  const out: Virt[] = [{ src: s, op: -1, mode: s.millingMode || "outside", toolId: s.toolId, depth: typeof s.millingDepth === "number" && Number.isFinite(s.millingDepth) ? s.millingDepth : fallback, finishAllow: s.finishAllow, millDir: s.millDir }];
  extraOps(s).forEach((o, i) => out.push({
    src: s, op: i, mode: o.kind, toolId: o.toolId, depth: o.depth, finishAllow: o.finishAllow || undefined, millDir: o.millDir,
    extra: { chamferW: o.chamferW, chamferSide: chamferSide(s), threadD: o.threadD, threadLeft: o.threadLeft, threadPitch: o.threadPitch, threadPasses: o.threadPasses, threadSpring: o.threadSpring, ...(o.kind === "cbore" ? { cboreD: o.cboreD } : {}) },
  }));
  return out;
}

const mmRing = (pts: { x: number; y: number }[]): Ring => pts.map(p => [p.x / PX, p.y / PX] as [number, number]);
/** Rusts Zusammenfassung zu einem Ergebnis von splitDrawing (für splitSummary) */
const summaryOf = new WeakMap<SplitResult, any>();

/**
 * Die Zeichnung an den Fugen teilen. Ändert `shapes` nicht; die Formen der Stücke sind neue Objekte mit neuen Kennungen.
 * Gerechnet wird nur in Rust (splitpieces.rs: Teil, Stücke, Meldungen; seamsplit.rs: Verbindungen der Fugen), sofort in
 * der WebAssembly-Datei. Das Fenster baut aus der Antwort die Formen (piecesFromSummary). Ohne Antwort ein Fehler.
 */
export function splitDrawing(shapes: any[], setup: SplitSetup, o: SplitOptions): SplitResult {
  const sum = rustNowIfKnown<any>("split_pieces_check", { job: splitJobForRust(shapes, setup, o) });
  if (!sum || !Array.isArray(sum.pieces) || !Array.isArray(sum.issues) || !Array.isArray(sum.part)) throw new Error("split_pieces_check: no answer from Rust");
  const lay = sum.part.length
    ? rustNowIfKnown<any>("seam_layout_check", { job: { part: sum.part, seams: setup.seams, toolDia: sum.toolDia, kind: sum.kind, shift: sum.kerfShift } })
    : { seams: [] };
  if (!lay || !Array.isArray(lay.seams)) throw new Error("seam_layout_check: " + (lay?.err ?? "no answer from Rust"));
  const pieces = piecesFromSummary(sum, shapes);
  if (!pieces) throw new Error("split_pieces_check: pieces do not fit the drawing");
  const r: SplitResult = {
    pieces, cols: sum.cols, rows: sum.rows, seams: lay.seams, issues: sum.issues, part: sum.part, bounds: sum.bounds,
    toolDia: sum.toolDia, kind: sum.kind, kerfShift: sum.kerfShift, ok: sum.ok === true,
  };
  summaryOf.set(r, sum);
  return r;
}

/**
 * Stück an die Bett-Ecke legen: sein Platzbedarf (mit Fräserbahn bzw. Anfahrbahn) beginnt bei 0 – ist noch Luft,
 * mit 1 mm Abstand. Verschiebt die Formen des Stücks (und den Ausschnitt eines noch nicht zugeschnittenen Bildes).
 */
export function placeAtCorner(p: Piece, bed: { w: number; h: number }): void {
  if (!p.extent) return;
  const w = p.extent.maxX - p.extent.minX, h = p.extent.maxY - p.extent.minY;
  const dx = -p.extent.minX + (w + 2 <= bed.w ? 1 : 0), dy = -p.extent.minY + (h + 2 <= bed.h ? 1 : 0);
  for (const s of p.shapes) {
    translateShape(s, dx * PX, dy * PX);
    if (s.cropMm) s.cropMm = { minX: s.cropMm.minX + dx, minY: s.cropMm.minY + dy, maxX: s.cropMm.maxX + dx, maxY: s.cropMm.maxY + dy };
  }
}

/** Fugen gleichmäßig: cols Spalten und rows Reihen über den Rahmen, Einstellungen wie `like` */
export function gridSeams(b: Box, cols: number, rows: number, like: Seam): Seam[] {
  const out: Seam[] = [];
  const c = Math.max(1, Math.min(MAX_SEAMS + 1, Math.round(cols))), r = Math.max(1, Math.min(MAX_SEAMS + 1, Math.round(rows)));
  for (let i = 1; i < c; i++) out.push({ ...like, axis: "x", pos: Math.round((b.minX + ((b.maxX - b.minX) * i) / c) * 100) / 100 });
  for (let j = 1; j < r; j++) out.push({ ...like, axis: "y", pos: Math.round((b.minY + ((b.maxY - b.minY) * j) / r) * 100) / 100 });
  return out;
}

/**
 * Kleinste gleichmäßige Aufteilung, bei der jedes Stück aufs Bett passt (null = geht auch mit MAX_SEAMS nicht).
 * Probiert wirklich: erst Spalten, dann Reihen dazu, bis kein Stück mehr zu groß ist.
 */
export function fitGrid(shapes: any[], like: Seam, o: SplitOptions): { cols: number; rows: number; seams: Seam[] } | null {
  const first = splitDrawing(shapes, { id: "fit", seams: [] }, o);
  if (!first.bounds) return null;
  const b = first.bounds, W = b.maxX - b.minX, H = b.maxY - b.minY;
  let cols = Math.max(1, Math.ceil(W / o.bed.w - 1e-9)), rows = Math.max(1, Math.ceil(H / o.bed.h - 1e-9));
  for (let tries = 0; tries < 2 * MAX_SEAMS; tries++) {
    if (cols > MAX_SEAMS + 1 || rows > MAX_SEAMS + 1) return null;
    const seams = gridSeams(b, cols, rows, like);
    const r = splitDrawing(shapes, { id: "fit", seams }, o);
    const bad = r.pieces.filter(p => !p.fits && p.extent);
    if (!bad.length) return { cols, rows, seams };
    // dort mehr teilen, wo ein Stück übersteht
    const wide = bad.some(p => p.extent!.maxX - p.extent!.minX > o.bed.w + 1e-6), high = bad.some(p => p.extent!.maxY - p.extent!.minY > o.bed.h + 1e-6);
    if (wide) cols++;
    if (high) rows++;
    if (!wide && !high) return null;
  }
  return null;
}

/** Fingerabdruck von Zeichnung und Fugen – ändert er sich, sind die erzeugten Stücke veraltet (Bilddaten zählen nicht) */
export function splitFingerprint(shapes: any[], setup: SplitSetup, toolInfo = ""): string {
  // die gewählten Schneid-Ebenen (Laser) zählen nur, wenn es welche gibt – ältere Fingerabdrücke bleiben gültig
  const what: any[] = [shapes, setup.seams, toolInfo];
  if (setup.cutLayers?.length) what.push(setup.cutLayers);
  const text = JSON.stringify(what, (k, v) => (k === "img" || k === "id" || k === "made" || k === "imp" ? undefined : typeof v === "number" ? Math.round(v * 1000) / 1000 : v));
  let h1 = 0x811c9dc5, h2 = 0x1b873593;
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    h1 = Math.imul(h1 ^ c, 0x01000193);
    h2 = Math.imul(h2 + c, 0x85ebca6b) ^ (h2 >>> 13);
  }
  return (h1 >>> 0).toString(36) + (h2 >>> 0).toString(36) + text.length.toString(36);
}

// =====================================================================
// VERGLEICH MIT RUST (src-tauri/src/splitpieces.rs)
// =====================================================================

/**
 * Auftrag für Rust: die Formen (ohne lange Texte wie Bilddaten) mit dem, was das Fenster dazu weiß – Bahn, Rahmen,
 * Bearbeitungen, Laser/Plasma-Angaben, Flöte – und eine Tabelle der Schneid-Radien. Rust teilt damit selbst.
 */
export function splitJobForRust(shapes: any[], setup: SplitSetup, o: SplitOptions) {
  const fallback = o.fallbackDepth ?? -2;
  const kind: SplitKind = o.kind ?? "mill", beam = kind !== "mill";
  const beamOf = (s: any): BeamInfo | null => (beam && o.beam ? o.beam(s) : null);
  const list = shapes.filter(s => s && !s.keepOut);
  const radius = new Map<string, { mode: string; toolId: string | null; depth: number; r: number }>();
  const addR = (mode: string, toolId: any, depth: number) => {
    const k = JSON.stringify([mode, toolId ?? null, depth]);
    if (!radius.has(k)) radius.set(k, { mode, toolId: typeof toolId === "string" ? toolId : null, depth, r: o.radiusOf({ mode, toolId, depth }) });
  };
  const BEAM_MODES = ["outside", "inside", "on-line", "fill", "face", "pocket", "vcarve", "engrave"];
  const entries = list.map(s => {
    let path: { pts: { x: number; y: number }[]; closed: boolean } | undefined;
    try { path = shapeToPaths(s)[0]; } catch { /* ohne Bahn */ }
    let bounds: Box | null = null;
    try { bounds = shapeBounds(s); } catch { /* ohne Maße */ }
    const ring = path && path.pts.length >= 2 ? mmRing(path.pts) : null;
    const closed = !!path?.closed && !!ring && ring.length >= 3;
    const bi = beamOf(s);
    const virts: Virt[] = beam
      ? [{ src: s, op: -1, mode: closed && bi?.cut ? "outside" : closed && bi?.fill ? "fill" : "on-line", out: s.millingMode || "outside", toolId: s.toolId, depth: typeof s.millingDepth === "number" && Number.isFinite(s.millingDepth) ? s.millingDepth : fallback }]
      : virtuals(s, fallback);
    addR(s.millingMode || "outside", s.toolId, Number(s.millingDepth) || 0);
    for (const v of virts) {
      addR(v.mode, v.toolId, v.depth);
      const t = typeof v.toolId === "string" ? v.toolId : undefined;
      for (const m of new Set([v.out ?? v.mode, v.mode, "outside", "inside", "face", "on-line"])) addR(m, t, Number(v.depth) || 0);
    }
    const lean = Object.fromEntries(Object.entries(s).filter(([, x]) => !(typeof x === "string" && x.length > 10000)));
    const probe = (m: string) => beamOf({ type: "polyline", millingMode: m, closed: true, points: [], laserLayerId: s.laserLayerId, plasmaCutId: s.plasmaCutId, laserOverride: s.laserOverride, source: s.source });
    return {
      s: lean, ring, closed, bounds, beam: bi, flute: fluteFits(s) ? fluteSettings(s) : null,
      virts: virts.map(({ src: _src, ...v }) => v),
      beamAs: beam ? Object.fromEntries([...new Set([...BEAM_MODES, ...virts.map(v => v.out ?? v.mode)])].map(m => [m, probe(m)])) : null,
    };
  });
  return JSON.parse(JSON.stringify({ shapes: entries, seams: setup.seams, bed: o.bed, kind, radius: [...radius.values()] }));
}

/** Ergebnis so, dass es mit Rust vergleichbar ist: Kopien als Stelle des Originals, Gruppen nach erstem Auftreten */
/** Stücke aus der Zusammenfassung (Rusts Antwort auf split_pieces_check) – wie splitShapes sie baut: ganze Formen als Kopie
 *  (neue Kennung, ohne gen/parentChainId), zugeschnittene als neue Polylinien mit allen Eigenschaften; jede Gruppen-Nummer
 *  wird eine neue Gruppe. shapes = dieselbe Zeichnung wie im Auftrag. null = passt nicht (dann gelten die Stücke des Fensters) */
export function piecesFromSummary(sum: any, shapes: any[]): Piece[] | null {
  const list = shapes.filter(s => s && !s.keepOut);
  if (!sum || !Array.isArray(sum.pieces)) return null;
  const gids = new Map<number, string>();
  const gid = (g: unknown) => {
    if (g === null || g === undefined) return undefined;
    if (typeof g !== "number") throw new Error("group");
    if (!gids.has(g)) gids.set(g, "grp-" + newId());
    return gids.get(g);
  };
  try {
    return sum.pieces.map((p: any) => ({
      name: p.name, col: p.col, row: p.row, region: p.region, extent: p.extent, fits: p.fits,
      shapes: (p.shapes as any[]).map(e => {
        if (e.copy !== undefined) {
          const o = list[e.copy];
          if (!o) throw new Error("copy");
          const k = cloneShape(o);
          k.id = newId();
          delete k.gen; delete k.parentChainId; delete k.groupId;
          const g = gid(e.group);
          if (g) k.groupId = g;
          if (e.cropMm) k.cropMm = e.cropMm;
          return k;
        }
        if (!Array.isArray(e.pts) || !e.pts.every((q: any) => Number.isFinite(q[0]) && Number.isFinite(q[1]))) throw new Error("points");
        const g = gid(e.group);
        return createPolyline(e.pts.map(([x, y]: [number, number]) => ({ x, y })), !!e.closed, e.mode, { ...e.props, ...(g ? { groupId: g } : {}) });
      }),
    }));
  } catch { return null; }
}

export function splitSummary(r: SplitResult) {
  return JSON.parse(JSON.stringify(summaryOf.get(r) ?? null));
}
