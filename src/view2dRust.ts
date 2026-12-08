/**
 * 2D-ANSICHT AUS RUST (src-ui/lib.rs) – die einzige Zeichnung des Arbeitsbereichs; die frühere in TypeScript (render.ts)
 * gibt es nicht mehr.
 *
 * Rust zeichnet über die Grafikkarte auf eine eigene Fläche HINTER der Fläche des Fensters: Hintergrund, Bett, Raster,
 * Bett-Rand, Lineal-Zahlen, die Formen, die Fräserbreite (auch Plasma-Schnittspalt, Taschen) und die Füllung der
 * Laser-Ebenen, Sperrzonen, Skizzen von 3D-Körpern, den roten Schein auf verbrauchter Fläche, „Werkzeug zu groß“ und das
 * Maschinen-Fadenkreuz, die Material-Platte (verbrauchte Fläche, Umriss), Haltestege, Plasma-Anfahrten (Einstich,
 * Pfeil, Punkt), Spannplatz, Werkzeug-Reihe, Werkzeug-Marken und die weiteren Betten daneben. Auch die Überlagerung
 * (Auswahlrahmen, Griffe, Fangpunkte, Zeichen-Vorschau, Maße, Zweiseitig, Teilen, Neu einlesen, Plotter-Weg, Statuszeile)
 * zeichnet Rust: die Zeichen-Funktionen laufen gegen eine Aufnahme (overlayRec.ts), Rust malt sie. Die Fläche des
 * Fensters bleibt leer und durchsichtig darüber. Stolpert Rust oder verliert es die Grafik, baut es die Fläche neu auf.
 * Bild-Formen und das Kamerabild rastert das Fenster wie bisher; Rust legt das fertige Bild nur auf die Grafikkarte.
 * Auch die Materialansicht (Oberfläche, Brandfarben, Schnittfugen) zeichnet Rust; die Kachel kommt aus src-ui/mattile.rs.
 * Hier wird nichts gerechnet: nur nachschlagen, womit eine Form gezeichnet wird (Werkzeug, Ebene), abgleichen, was sich
 * geändert hat, und Rust zeichnen lassen. Nur Anzeige.
 */
import { options } from "./editor/editorState";
import { canvasColors, isLight } from "./theme";
import { isLaser, isLathe, isPlasma, isPlotter } from "./machineMode";
import { toolForShape, toolColor } from "./toolLibrary";
import { layerForShape, layerHasFill } from "./laserLayers";
import { cutForShape } from "./plasmaCuts";
import { planShape, shapeOp } from "./plasmaCam";
import { materialLook, materialTile, materialView } from "./materialView";
import { cameraUnderlay } from "./camera/cameraOverlay";
import { loadRustUi } from "./rustUi";
import { isInch } from "./units";
import { getStock, hasUsedArea, shapeOnUsedArea, stockOptions } from "./stock";
import { liveMachinePos } from "./render";
import { toolBadges } from "./toolView";
import { placeDeco } from "./placesView";
import { rackDeco } from "./rackView";
import { shownImage } from "./raster/imageShape";
import { otherBedsLook } from "./editor/beds";
import { OverlayRec } from "./overlayRec";

interface RustView {
  add(changed: string): number;
  too_big(): string;
  sync(changed: string, order: string): number;
  set_selected(json: string): void;
  set_theme(json: string, light: boolean): void;
  set_crosshair(x: number, y: number): void;
  set_bare(on: boolean): void;
  set_deco(json: string): void;
  set_images(json: string): void;
  has_image(key: number): boolean;
  put_image(key: number, canvas: HTMLCanvasElement): void;
  set_camera(canvas: HTMLCanvasElement | undefined, opacity: number): void;
  set_material(key: string, tile: HTMLCanvasElement | undefined): void;
  set_beds(json: string): void;
  overlay(nums: Float64Array, strs: string): void;
  set_stock(info: string, used: Uint8Array): void;
  draw(width: number, height: number, offX: number, offY: number, scale: number, bedW: number, bedH: number, inch: boolean, dpr: number, finish: boolean): void;
  last_stats(): Int32Array | number[];
  free?(): void;
}

let view: RustView | null = null;
let glCanvas: HTMLCanvasElement | null = null;
let loading: Promise<void> | null = null;
let failed = false;
const sigs = new Map<string, number>();
let lastOrder = "", lastSel = "", lastTheme = "", lastStock = "", lastDeco = "", lastPics = "", lastMat = "", lastBeds = "", radius = "", camShown = false;
/** Formen, die noch nach Rust müssen (neu oder geändert), und ob Rust neu aufbauen muss */
let queue: any[] = [], rebuild = false, pumping = false;
/** bis zu so vielen Punkten geht Neues sofort nach Rust, darüber in Häppchen im Hintergrund */
const SYNC_NOW_POINTS = 20_000;
let stats = { checkMs: 0, drawMs: 0, segments: 0, calls: 0 };
let tooBig = new Set<string>();
/** Formen, in die das Werkzeug nicht passt (Rust hat es beim Versetzen gemerkt; das Fenster markiert sie rot) */
export const rust2dTooBig = () => tooBig;
/** Messwerte des letzten Bildes (Abgleich, Zeichnen, Linienstücke, Zeichen-Aufrufe) */
export const rust2dStats = () => ({ ...stats });

/** Rust-Teil laden (einmal, im Hintergrund); danach neu zeichnen lassen */
function load(host: HTMLCanvasElement) {
  if (loading || failed) return;
  loading = (async () => {
    try {
      const ui = await loadRustUi();
      if (!ui) throw new Error("Rust UI not loaded");
      glCanvas = document.createElement("canvas");
      glCanvas.id = "cnc-gl";
      glCanvas.setAttribute("aria-hidden", "true");
      host.parentElement?.insertBefore(glCanvas, host);
      view = new ui.View2d(glCanvas) as RustView;
      // Safari (die App auf dem Mac) hält nur wenige Grafik-Flächen gleichzeitig und nimmt der ältesten die Grafik weg,
      // wenn z. B. die Simulation neue anlegt. Dann zeichnet Rust nichts mehr (Bett leer, Verschieben ohne Bild – gesehen
      // von Andreas): Fläche wegwerfen und beim nächsten Bild neu aufbauen
      glCanvas.addEventListener("webglcontextlost", e => { e.preventDefault(); contextLost(); });
      window.dispatchEvent(new Event("cnc-redraw"));
    } catch (e) {
      failed = true;
      glCanvas?.remove();
      glCanvas = null;
      console.warn("Rust 2D view not available:", e);
    }
  })();
}

let losses = 0, lastRebuild = 0;
/** nach einem Fehler: Fläche neu aufbauen, höchstens einmal je Sekunde (sonst ginge jedes Bild erneut schief) */
function rebuildSoon() {
  const now = performance.now();
  if (now - lastRebuild < 1000) { setTimeout(() => window.dispatchEvent(new Event("cnc-redraw")), 1000); return; }
  lastRebuild = now;
  contextLost();
}
/** Grafik verloren (oder Rust ist gestolpert): alles vergessen, was Rust schon hatte; das nächste Bild baut die Fläche
 * neu auf. Eine andere Zeichnung gibt es nicht mehr – darum immer wieder neu, nur nicht öfter als einmal je Sekunde */
function contextLost() {
  console.warn("Rust 2D view lost its graphics context; building it again");
  try { view?.free?.(); } catch { /* schon weg */ }
  view = null;
  glCanvas?.remove();
  glCanvas = null;
  loading = null;
  losses++;
  sigs.clear();
  queue = []; rebuild = false;
  lastOrder = lastSel = lastTheme = lastStock = lastDeco = lastPics = lastMat = lastBeds = "";
  camShown = false;
  window.dispatchEvent(new Event("cnc-redraw"));
}

/** Formen, die Rust zeichnet (Bild-Formen: Umriss als geschlossene Linie, das Bild selbst über set_images) */
const byRust = (s: any) => !!s;

/** Nummer je gerastertem Bild (gleiche Zeichenfläche = gleiches Bild, nur einmal hochladen) */
const canvasKeys = new WeakMap<HTMLCanvasElement, number>();
let nextCanvasKey = 1;
const canvasKey = (c: HTMLCanvasElement) => { let k = canvasKeys.get(c); if (!k) { k = nextCanvasKey++; canvasKeys.set(c, k); } return k; };

/** Punkte-Listen, schon geprüft: gleiche Liste und gleiche Länge = gleiche Punkte (außer bei ausgewählten Formen, die
 * werden immer ganz geprüft – nur dort ändert man einzelne Punkte, ohne dass die Liste neu entsteht) */
const known = new WeakMap<object, { n: number; h: number }>();

/** Womit eine Form gezeichnet wird – nachgeschlagen in Werkzeugen, Laser-Ebenen, Plasma-Schnitten (wie render.ts / toolView.ts) */
interface Look {
  band: { d: number; color: string } | null; stroke: string | null; fill: { group: string; color: string; raw?: boolean } | null;
  /** Materialansicht: Linienbreite (Welt-Pixel, 0 = keine Kontur) und Mindestbreite (Bildschirm-Pixel) */
  mat: [number, number] | null;
  /** Sperrzone oder Skizze eines 3D-Körpers (gestrichelt, ohne Werkzeug); used = liegt auf verbrauchter Fläche */
  kind: "keep" | "sketch" | null; used: boolean;
  /** Haltestege: Fräse (auf der Bahn, mit Höhe), Plasma (auf der Bahn), Laser (auf der Kontur) */
  tabs: "mill" | "plasma" | "laser" | null;
  /** Plasma: Anfahrten aus der Planung (Rust, cutplan.rs) in mm */
  plasma: PlasmaLook | null;
  /** Nummer des Plans (für die Prüfsumme; -1 = Ankörn-Punkt) */
  plasmaN: number;
}
type XY = [number, number];
interface PlasmaLook { color: string; spot?: XY; plans?: { lead: XY | null; st: XY; p1: XY | null; out: XY | null; e: XY }[]; tooSmall?: boolean }
/** Plasma-Anfahrten je Plan (gleicher Plan = gleiches Objekt aus planShape) – mit Nummer für die Prüfsumme */
const leadLooks = new WeakMap<object, { look: PlasmaLook; n: number }>();
let leadN = 0;
const xy = (p: { x: number; y: number }): XY => [p.x, p.y];
function plasmaLook(s: any): { look: PlasmaLook; n: number } | null {
  const cut = cutForShape(s);
  if (!cut) return null;
  const what = shapeOp(s);
  if (what.op === "skip") return null;
  if (what.op === "spot") return { look: { color: cut.color, spot: xy(what.at) }, n: -1 };
  const sp = planShape(s, cut);
  let l = leadLooks.get(sp);
  if (!l || l.look.color !== cut.color) {
    l = {
      look: {
        color: cut.color, tooSmall: !!sp.tooSmall,
        plans: sp.plans.map(p => ({ lead: p.lead ? xy(p.lead) : null, st: xy(p.pts[0]), p1: p.pts.length > 1 ? xy(p.pts[1]) : null, out: p.out ? xy(p.out) : null, e: xy(p.over.length ? p.over[p.over.length - 1] : p.pts[0]) }))
      },
      n: ++leadN
    };
    leadLooks.set(sp, l);
  }
  return l;
}
function lookOf(s: any, used: boolean): Look {
  const look: Look = { band: null, stroke: null, fill: null, mat: null, kind: null, used: false, tabs: null, plasma: null, plasmaN: 0 };
  const m = materialView();
  if (m) {
    // Materialansicht: Brandfarbe oder Schnittfuge, Füllungen in Materialfarben (wie drawMaterialShapes)
    const ml = materialLook(s, m);
    look.stroke = ml.stroke;
    look.mat = [ml.w, ml.min];
    look.fill = ml.fill ? { ...ml.fill, raw: true } : null;
    return look;
  }
  if (s.keepOut) look.kind = "keep";
  else if (s.noMill) look.kind = "sketch";
  if (look.kind) return look;
  look.used = used && shapeOnUsedArea(s);
  if (s.type === "image") {
    // Bild-Form: nur der Umriss (keine Füllung, kein Fräser, keine Stege – wie im Fenster)
    if (isLaser()) look.stroke = layerForShape(s)?.color || "#ff4040";
    else if (isLathe()) look.stroke = isLight() ? "#1a6fb5" : "#36b3ff";
    return look;
  }
  if (isLaser()) {
    const l = layerForShape(s);
    look.stroke = l?.color || "#ff4040";
    if (l && layerHasFill(l)) look.fill = { group: l.id, color: l.color };
    look.tabs = "laser";
  } else if (isLathe()) look.stroke = isLight() ? "#1a6fb5" : "#36b3ff";
  else if (isPlasma()) {
    const c = options.showTools ? cutForShape(s) : null;
    if (c) { look.band = { d: Math.max(c.kerf, 0.3), color: c.color }; look.tabs = "plasma"; }
    const pl = plasmaLook(s);
    look.plasma = pl?.look ?? null;
    look.plasmaN = pl?.n ?? 0;
  } else if (options.showTools && !isPlotter()) {
    const t = toolForShape(s);
    if (t) { look.band = { d: t.diameter, color: toolColor(t) }; look.tabs = "mill"; }
  }
  return look;
}

/** Prüfsumme einer Form über alles, was Rust zum Zeichnen braucht (shape_to_paths: Art, Lage, Punkte; Farbe, Werkzeug) */
function sigOf(s: any, selected: boolean, look: Look): number {
  let h = 2166136261;
  const mix = (v: number) => { h = Math.imul(h ^ ((v * 4096) | 0), 16777619); h = Math.imul(h ^ ((v / 1048576) | 0), 16777619); };
  const text = `${s.type}|${s.millingMode ?? ""}|${s.closed ? 1 : 0}|${look.band ? look.band.d + look.band.color : ""}|${look.stroke ?? ""}|${look.fill ? look.fill.group + look.fill.color : ""}|${look.mat ? look.mat.join(",") : ""}|${look.kind ?? ""}|${look.used ? 1 : 0}|${look.tabs ?? ""}|${s.tabMode ?? ""}|${s.tabN ?? ""}|${s.tabLen ?? ""}|${s.tabH ?? ""}|${Array.isArray(s.tabPts) ? s.tabPts.join(",") : ""}|${look.plasma ? (look.plasma.spot ? look.plasma.spot.join(",") : look.plasmaN) + look.plasma.color : ""}`;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  for (const v of [s.x, s.y, s.w, s.h, s.midX, s.midY]) mix(typeof v === "number" ? v : NaN);
  const pts = s.points;
  if (Array.isArray(pts)) {
    const k = known.get(pts);
    let ph: number;
    if (k && k.n === pts.length && !selected) ph = k.h;
    else {
      let q = 2166136261;
      const m = (v: number) => { q = Math.imul(q ^ ((v * 4096) | 0), 16777619); q = Math.imul(q ^ ((v / 1048576) | 0), 16777619); };
      m(pts.length);
      for (const p of pts) { m(p?.x ?? NaN); m(p?.y ?? NaN); }
      ph = q >>> 0;
      known.set(pts, { n: pts.length, h: ph });
    }
    mix(ph);
  }
  return h >>> 0;
}
/** Prüfsumme der Formen eines anderen Bettes (die Liste ändert sich dort nur als Ganzes oder in der Länge) */
const NO_LOOK: Look = { band: null, stroke: null, fill: null, mat: null, kind: null, used: false, tabs: null, plasma: null, plasmaN: 0 };
const bedSigs = new WeakMap<any[], { n: number; h: number }>();
function bedSig(list: any[]): number {
  const k = bedSigs.get(list);
  if (k && k.n === list.length) return k.h;
  let h = list.length;
  for (const s of list) h = Math.imul(h ^ sigOf(s, false, NO_LOOK), 16777619);
  bedSigs.set(list, { n: list.length, h: h >>> 0 });
  return h >>> 0;
}
/** nur die Lage einer Form (andere Betten: dünne Linie, keine Farbe, kein Werkzeug) */
const geom = (s: any) => ({
  type: s.type === "image" ? "polyline" : s.type, x: s.x, y: s.y, w: s.w, h: s.h, midX: s.midX, midY: s.midY,
  closed: s.type === "image" ? true : s.closed, points: s.points
});

/** nur, was Rust braucht */
const slim = (s: any, id: string, look: Look) => ({
  id, type: s.type === "image" ? "polyline" : s.type, x: s.x, y: s.y, w: s.w, h: s.h, midX: s.midX, midY: s.midY,
  closed: s.type === "image" ? true : s.closed, points: s.points, millingMode: s.millingMode,
  tabMode: s.tabMode, tabN: s.tabN, tabLen: s.tabLen, tabH: s.tabH, tabPts: s.tabPts, ...look
});

/**
 * Alles Nötige nach Rust geben (nur Geändertes): Formen, Auswahl, Farben, Platte, Spannplatz, Bilder, Material, Kamera,
 * weitere Betten. false = viel Neues, geht gerade in Häppchen nach Rust (bis dahin zeichnet das Fenster selbst)
 */
function syncView(view: RustView, shapes: any[], selected: string[], bedW: number, bedH: number): boolean {
  // nur Geändertes nach Rust schicken
  const order: string[] = [], seen = new Set<string>();
  const sel = new Set(selected);
  const used = hasUsedArea();
  shapes.forEach((s, i) => {
    if (!byRust(s)) return;
    const id = typeof s.id === "string" && s.id && !seen.has(s.id) ? s.id : `#${i}`;
    seen.add(id);
    order.push(id);
    const look = lookOf(s, used), sig = sigOf(s, sel.has(s.id), look);
    if (sigs.get(id) !== sig) { sigs.set(id, sig); queue.push(slim(s, id, look)); }
  });
  for (const id of [...sigs.keys()]) if (!seen.has(id)) sigs.delete(id);
  const orderKey = order.join("\n");
  // Viel Neues (große Zeichnung geladen): im Hintergrund in Häppchen nach Rust, bis dahin zeichnet das Fenster wie bisher
  if (queue.length && (pumping || pointsIn(queue) > SYNC_NOW_POINTS)) { pump(); return false; }
  if (queue.length) { view.add(JSON.stringify(queue)); queue = []; rebuild = true; }
  if (rebuild || orderKey !== lastOrder) {
    view.sync("[]", JSON.stringify(order));
    lastOrder = orderKey;
    rebuild = false;
    tooBig = new Set(JSON.parse(view.too_big()) as string[]);
  }
  const selKey = selected.join("\n");
  if (selKey !== lastSel) { view.set_selected(JSON.stringify(selected)); lastSel = selKey; }
  const theme = JSON.stringify(canvasColors()) + isLight();
  if (theme !== lastTheme) { view.set_theme(JSON.stringify(canvasColors()), isLight()); lastTheme = theme; }
  view.set_crosshair(liveMachinePos.x, liveMachinePos.y);
  // Material-Platte (wie drawStock in stock.ts): nur nach Rust, wenn sie sich geändert hat
  const ps = getStock();
  const info = {
    x: ps.x, y: ps.y, w: ps.w, h: ps.h, cell: ps.cell, cols: ps.cols, rows: ps.rows, own: ps.own,
    used: stockOptions.show && used,
    outline: !!(ps.x || ps.y || Math.abs(ps.w - bedW) > 0.01 || Math.abs(ps.h - bedH) > 0.01)
  };
  const stockKey = JSON.stringify(info) + ps.version;
  if (stockKey !== lastStock) { view.set_stock(JSON.stringify(info), ps.used); lastStock = stockKey; }
  // Spannplatz, Werkzeug-Reihe, Werkzeug-Marken (nur Lage und Farben; Rust malt)
  const showBadges = options.showTools && !isLaser() && !isPlasma() && !isLathe();
  const mat = materialView();
  // Materialansicht: nur Oberfläche, Formen und Fadenkreuz (wie render.ts)
  const deco = mat ? "{}" : JSON.stringify({ badges: showBadges ? toolBadges(shapes) : [], place: placeDeco(), rack: rackDeco() });
  if (deco !== lastDeco) { view.set_deco(deco); lastDeco = deco; }
  // Bild-Formen: fertig gerastertes Bild (imageShape.ts) einmal hochladen, Lage jedes Bild
  const pics: { key: number; p: number[]; gw: number }[] = [];
  for (const s of shapes) {
    if (s?.type !== "image" || !Array.isArray(s.points) || s.points.length < 4) continue;
    const v = shownImage(s, mat?.burn);
    const key = v ? canvasKey(v.canvas) : 0;
    if (v && !view.has_image(key)) view.put_image(key, v.canvas);
    const [p0, p1, , p3] = s.points;
    pics.push({ key, p: [p0.x, p0.y, p1.x, p1.y, p3.x, p3.y], gw: v?.gw ?? 0 });
  }
  const picKey = JSON.stringify(pics);
  if (picKey !== lastPics) { view.set_images(picKey); lastPics = picKey; }
  const matKey = mat ? mat.id : "";
  if (matKey !== lastMat) { view.set_material(matKey, mat ? materialTile(mat) : undefined); lastMat = matKey; }
  // Kamerabild (live): jedes Bild neu
  const cam = cameraUnderlay.on && cameraUnderlay.image instanceof HTMLCanvasElement ? cameraUnderlay.image : undefined;
  if (cam || camShown) { view.set_camera(cam, cameraUnderlay.opacity); camShown = !!cam; }
  // weitere Betten blass daneben (beds.ts drawOtherBeds): Lage, Farben, Namen; die Formen nur, wenn sie sich änderten
  const bl = otherBedsLook();
  const bedKey = bl ? JSON.stringify({ ...bl, beds: bl.beds.map(b => ({ ...b, shapes: bedSig(b.shapes) })) }) : "";
  if (bedKey !== lastBeds) {
    view.set_beds(bl ? JSON.stringify({ ...bl, beds: bl.beds.map(b => ({ ...b, shapes: b.shapes.map(geom) })) }) : "");
    lastBeds = bedKey;
  }
  return true;
}

/**
 * Bild zeichnen lassen. Antwort: true = Rust hat Grund, Bett, Raster und die Formen gezeichnet (das Fenster zeichnet
 * dann nur den Rest), false = das Fenster zeichnet alles selbst
 */
export function rust2dDraw(host: HTMLCanvasElement, shapes: any[], selected: string[], offX: number, offY: number, scale: number, bedW: number, bedH: number): boolean {
  if (!view || !glCanvas) { load(host); return false; }
  // gleiche Größe und Lage wie die Zeichenfläche, aber in voller Bildschirm-Auflösung (Retina: doppelt so viele Bildpunkte –
  // sonst werden Zahlen und Linien unscharf hochgezogen; gefunden von Andreas)
  const dpr = Math.min(4, Math.max(1, window.devicePixelRatio || 1));
  const gw = Math.round(host.width * dpr), gh = Math.round(host.height * dpr);
  if (glCanvas.width !== gw) glCanvas.width = gw;
  if (glCanvas.height !== gh) glCanvas.height = gh;
  const st = glCanvas.style;
  st.display = "block"; st.position = "absolute"; st.pointerEvents = "none"; st.zIndex = "0";
  st.left = host.offsetLeft + "px"; st.top = host.offsetTop + "px";
  st.width = host.clientWidth + "px"; st.height = host.clientHeight + "px";
  if (!radius) radius = getComputedStyle(host).borderRadius || "0";
  st.borderRadius = radius;
  const t0 = performance.now();
  try {
    if (!syncView(view, shapes, selected, bedW, bedH)) return false;
    const t1 = performance.now();
    view.draw(gw, gh, offX, offY, scale, bedW, bedH, isInch(), gw / host.width, false);
    const k = view.last_stats();
    stats = { checkMs: t1 - t0, drawMs: performance.now() - t1, segments: k[0], calls: k[1] };
    return true;
  } catch (e) {
    // Rust ist gestolpert: Fläche neu aufbauen (contextLost zeichnet danach neu)
    console.warn("Rust 2D view failed, building it again:", e);
    rust2dHide();
    rebuildSoon();
    return false;
  }
}

/** Punkte in einer Liste von Formen (wie viel Arbeit Rust damit hat) */
function pointsIn(list: any[]): number {
  let n = 0;
  for (const s of list) n += Array.isArray(s.points) ? s.points.length : 64;
  return n;
}

/** Wartende Formen in Häppchen nach Rust geben (je Häppchen höchstens ~10 ms), danach neu zeichnen */
function pump() {
  if (pumping || !view) return;
  pumping = true;
  const step = () => {
    if (!view) { pumping = false; return; }
    const t0 = performance.now();
    try {
      while (queue.length && performance.now() - t0 < 10) {
        let n = 0, k = 0;
        while (k < queue.length && n < 4000) n += Array.isArray(queue[k].points) ? queue[k].points.length : 64, k++;
        view.add(JSON.stringify(queue.splice(0, Math.max(1, k))));
        rebuild = true;
      }
    } catch (e) {
      pumping = false; rust2dHide(); console.warn("Rust 2D view failed, building it again:", e);
      rebuildSoon();
      return;
    }
    if (queue.length) { setTimeout(step, 0); return; }
    pumping = false;
    window.dispatchEvent(new Event("cnc-redraw"));
  };
  setTimeout(step, 0);
}

const rec = new OverlayRec();
/**
 * Überlagerung für Rust: eine leere Aufnahme, gegen die die bisherigen Zeichen-Funktionen laufen (Auswahl, Griffe,
 * Fangpunkte, Zweiseitig, Teilen, Neu einlesen, Plotter, Statuszeile). Danach rust2dOverlayDraw()
 */
export function rust2dOverlayCtx(): CanvasRenderingContext2D {
  rec.reset();
  return rec as unknown as CanvasRenderingContext2D;
}
/** Aufgenommene Überlagerung von Rust über das eben gezeichnete Bild legen lassen */
export function rust2dOverlayDraw() {
  if (!view || !rec.nums.length) return;
  try {
    view.overlay(new Float64Array(rec.nums), rec.strs.join("\u0001"));
  } catch (e) {
    console.warn("Rust overlay failed:", e);
  }
}

/**
 * Bild für den Block im 3D-Entwurf: nur die Zeichnung (durchsichtig, ohne Grund, Bett, Raster und Lineal – wie
 * drawEverything(…, bare)) und darüber die Überlagerung, die `over` gegen eine Aufnahme malt (Griffe, Fang, Vorschau,
 * Zweiseitig, Teilen). Rust malt auf seine (dann versteckte) Fläche in der Größe von `target`, das Bild wird gleich
 * danach hineinkopiert. false = Rust kann gerade nicht (Schalter aus, noch nicht geladen, Materialansicht, viel Neues
 * unterwegs): dann bleibt das Bild für diesmal leer. Nur Anzeige.
 */
export function rust2dSheet(host: HTMLCanvasElement, target: HTMLCanvasElement, shapes: any[], selected: string[], offX: number, offY: number, scale: number, bedW: number, bedH: number, over: (ctx: CanvasRenderingContext2D) => void): boolean {
  if (failed) return false;
  if (!view || !glCanvas) { load(host); return false; }
  const c = target.getContext("2d");
  if (!c) return false;
  const w = Math.max(1, target.width), h = Math.max(1, target.height);
  try {
    if (!syncView(view, shapes, selected, bedW, bedH)) return false;
    if (glCanvas.width !== w) glCanvas.width = w;
    if (glCanvas.height !== h) glCanvas.height = h;
    view.set_bare(true);
    try { view.draw(w, h, offX, offY, scale, bedW, bedH, isInch(), 1, false); }
    finally { view.set_bare(false); }
    rec.reset();
    over(rec as unknown as CanvasRenderingContext2D);
    if (rec.nums.length) view.overlay(new Float64Array(rec.nums), rec.strs.join("\u0001"));
    // gleich kopieren: ohne preserveDrawingBuffer ist das Bild nach dieser Aufgabe weg
    c.save();
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.globalAlpha = 1;
    c.clearRect(0, 0, w, h);
    c.drawImage(glCanvas, 0, 0);
    c.restore();
    return true;
  } catch (e) {
    console.warn("Rust 3D design sheet:", e);
    return false;
  }
}

/** Rust-Fläche verstecken (3D-Entwurf, noch nicht geladen) */
export function rust2dHide() {
  if (glCanvas) glCanvas.style.display = "none";
}
