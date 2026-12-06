/**
 * MANDALA-GENERATOR – Fenster (wie der Box-Generator): Werte wählen, Vorschau, „Erstellen“ setzt die Formen ein.
 * Die Geometrie entsteht in mandala.ts. Ergebnis: Außenkontur („außen“) + Muster als Löcher („innen“) oder als
 * Gravur („Mitte“), alles in einer Gruppe – zum Lasern oder Fräsen.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { createPolyline, MM_TO_PIXEL } from "../shapeTransform";
import { t } from "../i18n/i18n";
import { MandalaOptions, Motif, Pt, MOTIFS, MANDALA_EDGES, MANDALA_CENTERS, type Mandala } from "../mandala";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_mandala";
const EDGES = MANDALA_EDGES, CENTERS = MANDALA_CENTERS;
const STYLES: (Motif | "mixed")[] = ["mixed", ...MOTIFS];

interface Opts extends MandalaOptions { engrave: boolean }
const DEF: Opts = { d: 150, n: 12, rings: 4, web: 2, edge: "petals", center: "flower", seed: 1, engrave: false, motif: "mixed" };

function load(): Opts {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: Opts = { ...DEF };
    for (const k of ["d", "n", "rings", "web", "seed"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) > 0) o[k] = Number(s[k]);
    if (EDGES.includes(s.edge)) o.edge = s.edge;
    if (CENTERS.includes(s.center)) o.center = s.center;
    if (STYLES.includes(s.motif)) o.motif = s.motif;
    if (typeof s.engrave === "boolean") o.engrave = s.engrave;
    return o;
  } catch { return { ...DEF }; }
}

/** Texte für das Fenster in Rust (src-ui/mandala.rs): alle Schlüssel, die es zeigt, schon übersetzt */
function rustTexts(): Record<string, string> {
  const keys = ["mand.title", "mand.desc", "mand.d", "mand.n", "mand.rings", "mand.web", "mand.motif", "mand.edge", "mand.center",
    "mand.engrave", "mand.dice", "mand.hint", "mand.create", "mand.info", "dlg.cancel",
    ...STYLES.map(k => "mand.motif." + k), ...EDGES.map(k => "mand.edge." + k), ...CENTERS.map(k => "mand.center." + k)];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("mandala", 20);
  return out;
}

/** Fertiges Mandala in die Zeichnung setzen */
function insertMandala(res: Mandala, m: Opts, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, m);
  // links unten aufs Bett (10 mm Rand) wie beim Box-Generator; größer als das Bett: Hinweis
  const bed = bedSizeMm(), R = m.d / 2;
  const cx = 10 + R, cy = 10 + R;
  if (m.d + 20 > Math.min(bed.w, bed.h)) log(t("mand.bigger", { d: m.d }));
  const toW = (pts: Pt[]) => pts.map(q => ({ x: (cx + q.x) * MM_TO_PIXEL, y: (cy + q.y) * MM_TO_PIXEL }));
  const extra = { source: t("mand.title"), groupId: "mandala-" + Math.random().toString(36).slice(2, 10) };
  const made: any[] = [createPolyline(toW(res.outer), true, "outside", extra)];
  for (const h of res.holes) made.push(createPolyline(toW(h), true, m.engrave ? "on-line" : "inside", extra));
  const st = app();
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
  log(t("mand.done", { n: res.holes.length }));
  done();
}

export function openMandalaDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/mandala.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte und Bilder des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    ui!.open_mandala_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), (json: string) => {
      const got = JSON.parse(json) as { o: Opts; r: Mandala };
      insertMandala(got.r, got.o, log, done);
    });
  }));
}
