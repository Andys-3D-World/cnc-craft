/**
 * PUZZLE-GENERATOR – Fenster (Generatoren): Größe, Form, Spalten × Reihen, Nasengröße, Unregelmäßigkeit, 🎲 neues Muster.
 * Bild: direkt im Fenster laden (kommt mit aufs Bett, Größe nach dem Bild) oder vorher auswählen – das Puzzle legt sich
 * genau darüber; sonst in die Bettmitte. „Nur im Puzzle gravieren“ setzt den Umriss als Bildmaske (wie Bild → Maske).
 * Die Linien kommen auf die stärkste Linien-Ebene (Schnitt), das Bild auf die Gravier-Ebene. Geometrie: puzzle.ts.
 */
import { icon } from "../ui/icons";
import { editImages, forgetSettings, loadSettings, saveSettings, editContext, genRefresh } from "./genRun";
import { openEngraveDialog } from "../raster/engraveDialog";
import { app, bedSizeMm } from "./editorState";
import { createPolyline, MM_TO_PIXEL } from "../shapeTransform";
import { selectedShapes, selectionBounds } from "./selection";
import { getLayers } from "../laserLayers";
import { createImageShape, toImageUV } from "../raster/imageShape";
import { t } from "../i18n/i18n";
import { PUZZLE_SHAPES, type PuzzleOptions, type PuzzleResult } from "../puzzle";
import type { XY } from "../nameConnect";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_puzzle";
interface Opts extends PuzzleOptions { over: boolean; clip: boolean }
const DEF: Opts = { w: 200, h: 150, cols: 8, rows: 6, shape: "rect", tab: 100, jitter: 50, seed: 1, over: true, clip: true };

function load(): Opts {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: Opts = { ...DEF };
    for (const k of ["w", "h", "cols", "rows", "tab", "jitter", "seed"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    if (PUZZLE_SHAPES.includes(s.shape)) o.shape = s.shape;
    if (typeof s.over === "boolean") o.over = s.over;
    if (typeof s.clip === "boolean") o.clip = s.clip;
    return o;
  } catch { return { ...DEF }; }
}

type Sel = { x: number; y: number; w: number; h: number } | null;
type Loaded = { name: string; bytes: Uint8Array; ratio: number; src: string } | null;

/** Texte für das Fenster in Rust (src-ui/pz.rs), schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = ["pz.title", "pz.desc", "pz.load", "pz.over", "pz.clip", "pz.clipTip", "pz.w", "pz.h", "pz.shape", "pz.cols", "pz.rows", "pz.tab", "pz.jitter",
    "pz.dice", "pz.info", "pz.hint", "pz.hintSel", "pz.create", "dlg.cancel", ...PUZZLE_SHAPES.map(k => "pz.shape." + k)];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("puzzle", 20);
  return out;
}

/** Bild aus einer Datei für das Puzzle lesen (Name, Daten, Seitenverhältnis, Vorschau); null = ging nicht */
async function readPicture(f: File): Promise<Loaded> {
  try {
    const bytes = new Uint8Array(await f.arrayBuffer());
    const probe = await createImageShape(f.name, bytes, 100, 0, 0);
    return { name: f.name, bytes, ratio: probe.img.ph / probe.img.pw, src: probe.img.src };
  } catch { return null; }
}

export function openPuzzleDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/pz.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  // die Auswahl jetzt lesen: beim Bearbeiten ist sie nur während des Öffnens leer (sonst wären die alten Teile „die Auswahl“)
  const info = selectionInfo();
  void loadRustUi().then(ui => inEdit(() => {
    const o = load();
    const { sel, img, selImg } = info;
    let loaded: Loaded = editImages()[0] ?? null;
    const first = loaded; // beim Bearbeiten: das Bild des alten Laufs (dessen Gravur bleibt) – ein neu gewähltes bekommt das Gravur-Fenster
    if (sel && o.over) { o.w = Math.round(sel.w * 10) / 10; o.h = Math.round(sel.h * 10) / 10; }
    // Bild wählen: das Fenster behält die Daten, Rust bekommt Name, Seitenverhältnis und Vorschau
    const pick = (cb: (json: string) => void) => {
      const inp = document.createElement("input");
      inp.type = "file";
      inp.accept = "image/png,image/jpeg,image/bmp,image/gif,image/webp,image/avif,.avif";
      inp.onchange = async () => {
        const f = inp.files?.[0];
        if (!f) return;
        const got = await readPicture(f);
        if (!got) { log(t("pz.loadFail")); return; }
        loaded = got;
        cb(JSON.stringify({ name: got.name, ratio: got.ratio, src: got.src }));
      };
      inp.click();
    };
    const ctx = { img: img?.img?.src ?? null, selImg: !!selImg, loaded: loaded ? { name: loaded.name, ratio: loaded.ratio, src: loaded.src } : null };
    ui!.open_puzzle_dialog(JSON.stringify(rustTexts()), JSON.stringify(o), JSON.stringify(sel), JSON.stringify(ctx), pick, (json: string) => {
      const { o: p, r } = JSON.parse(json) as { o: Opts; r: PuzzleResult };
      void insertPuzzle(p, r, o, sel, selImg, loaded, loaded !== first, log, done);
    });
  }));
}

/** Auswahl beim Öffnen: Größe und Lage (mm, Y nach oben), ein einzelnes ungedrehtes Bild für die Vorschau, genau ein Bild für die Maske */
function selectionInfo(): { sel: Sel; img: any; selImg: any } {
  const sb = selectionBounds();
  const sel = sb && sb.maxX - sb.minX > 2 && sb.maxY - sb.minY > 2
    ? { x: sb.minX / MM_TO_PIXEL, y: sb.minY / MM_TO_PIXEL, w: (sb.maxX - sb.minX) / MM_TO_PIXEL, h: (sb.maxY - sb.minY) / MM_TO_PIXEL } : null;
  const shapes = selectedShapes();
  const img = shapes.length === 1 && shapes[0].type === "image" && shapes[0].img?.src && Math.abs(shapes[0].points[0].y - shapes[0].points[1].y) < 1e-6 ? shapes[0] : null;
  const selImgs = shapes.filter((q: any) => q.type === "image"), selImg = selImgs.length === 1 ? selImgs[0] : null;
  return { sel, img, selImg };
}

/**
 * Einstellungen merken und das Puzzle einfügen (Linien auf die Schnitt-Ebene, Bild mit Maske) – für das Rust-Fenster.
 * `fresh`: das Bild wurde in diesem Fenster neu geladen – dann kommt danach wie beim Bild-Import das Gravur-Fenster
 */
async function insertPuzzle(p: Opts, r: PuzzleResult, o: Opts, sel: Sel, selImg: any, loaded: Loaded, fresh: boolean, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, { ...p, w: p.over && sel ? o.w : p.w, h: p.over && sel ? o.h : p.h });
  const bed = bedSizeMm();
  const x0 = p.over && sel ? sel.x : (bed.w - p.w) / 2, y0 = p.over && sel ? sel.y : (bed.h - p.h) / 2;
  const toW = (pts: XY[]) => pts.map(([x, y]) => ({ x: (x0 + x) * MM_TO_PIXEL, y: (y0 + y) * MM_TO_PIXEL }));
  // alles auf die Schnitt-Ebene (stärkste Linien-Ebene), an der Fräse auf der Linie
  const cutL = getLayers().filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  const extra = { source: t("pz.title"), groupId: "puzzle-" + Math.random().toString(36).slice(2, 10), ...(cutL ? { laserLayerId: cutL.id } : {}) };
  const made: any[] = [createPolyline(toW(r.outline), true, "on-line", extra), ...r.lines.map(l => createPolyline(toW(l.pts), false, "on-line", extra))];
  // Bild: das geladene kommt mit aufs Bett (Gravier-Ebene); Maske = Puzzle-Umriss, damit nur im Puzzle graviert wird
  let pic: any = p.over ? selImg : null;
  if (pic) forgetSettings(); // die Maske hängt an einem Bild außerhalb des Puzzles: später nicht bearbeitbar
  if (loaded) {
    pic = await createImageShape(loaded.name, loaded.bytes, p.w, x0, y0);
    const engL = getLayers().find(l => l.mode === "fill");
    if (engL) pic.laserLayerId = engL.id;
    made.unshift(pic);
  }
  if (pic && p.clip) pic.img = { ...pic.img, mask: [toW(r.outline).map(q => toImageUV(pic, q))] };
  const st = app();
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
  log(t(pic && p.clip ? "pz.doneClip" : "pz.done", { n: p.cols * p.rows }));
  done();
  // wie beim Bild-Import: Gravur gleich einstellen (beim Bearbeiten bleibt das Bild dasselbe Objekt, nur ersetzt an seiner Stelle)
  if (fresh && loaded && pic) openEngraveDialog(pic, log, genRefresh);
}
