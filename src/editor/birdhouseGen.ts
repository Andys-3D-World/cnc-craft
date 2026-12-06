/**
 * VOGELHAUS-GENERATOR – Fenster (wie der Box-Generator): Art wählen (Nistkasten oder Anhänger), Maße eingeben,
 * Vorschau (Platten oder 3D), Platten aufs Bett. Die Geometrie entsteht in birdhouse.ts.
 * Jede Art merkt sich ihre eigenen Werte – beim Umschalten kommen die zuletzt benutzten wieder.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { createPolyline, MM_TO_PIXEL } from "../shapeTransform";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { HOLE_SIZES, HANGERS, ENTRANCES, BASES, ROOF_EDGES, type BirdhouseOptions, type BirdKind } from "../birdhouse";
import { Box3DView } from "./box3d";
import { layout } from "./boxGen";
import type { Panel } from "../box";

const KEY = "cnc_craft_birdhouse";

const VIEW_KEY = "cnc_craft_box_view"; // dieselbe Wahl wie beim Box-Generator: "2d" oder "3d"
const KINDS: BirdKind[] = ["nest", "ornament"];
const DEF: Record<BirdKind, BirdhouseOptions> = {
  nest: { w: 120, d: 120, h: 180, t: 6, finger: 15, kerf: 0.1, pitch: 40, overhang: 20, hole: 32,
    perch: false, drain: true, vent: true, hang: true, door: false, kind: "nest", roofTabs: true, roofEdge: "plain", edgeCount: 0 },
  ornament: { w: 40, d: 34, h: 32, t: 3, finger: 8, kerf: 0.1, pitch: 45, overhang: 4, hole: 14, perch: true,
    drain: false, vent: false, hang: false, door: false, kind: "ornament", hanger: "ring", entrance: "circle", frame: true, base: "rect", baseMargin: 5,
    roofTabs: true, roofEdge: "scallops", edgeCount: 0 }
};
const NUMS = ["w", "d", "h", "t", "finger", "kerf", "pitch", "overhang", "hole", "baseMargin", "edgeCount"] as const;
const FLAGS = ["perch", "drain", "vent", "hang", "door", "frame", "roofTabs"] as const;

type Store = { kind: BirdKind } & Record<BirdKind, BirdhouseOptions>;
function clean(s: any, kind: BirdKind): BirdhouseOptions {
  const o: BirdhouseOptions = { ...DEF[kind] };
  if (!s || typeof s !== "object") return o;
  for (const k of NUMS) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
  for (const k of FLAGS) if (typeof s[k] === "boolean") o[k] = s[k];
  if (HANGERS.includes(s.hanger)) o.hanger = s.hanger;
  if (ENTRANCES.includes(s.entrance)) o.entrance = s.entrance;
  if (BASES.includes(s.base)) o.base = s.base;
  if (ROOF_EDGES.includes(s.roofEdge)) o.roofEdge = s.roofEdge;
  if (kind === "nest" && !HOLE_SIZES.includes(o.hole)) o.hole = DEF.nest.hole;
  o.kind = kind;
  return o;
}
function load(): Store {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    // ältere Version: ein einzelner Nistkasten ohne „kind“
    if (!s.nest && !s.ornament) return { kind: "nest", nest: clean(s, "nest"), ornament: clean(null, "ornament") };
    return { kind: KINDS.includes(s.kind) ? s.kind : "nest", nest: clean(s.nest, "nest"), ornament: clean(s.ornament, "ornament") };
  } catch { return { kind: "nest", nest: clean(null, "nest"), ornament: clean(null, "ornament") }; }
}

/** Texte für das Fenster in Rust (src-ui/bh.rs), schon übersetzt – alle bh.*-Texte und die geteilten des Box-Generators */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("bh."), "box.t", "box.finger", "box.kerf", "box.view.flat", "box.view.3d", "box.view.explode", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("birdhouse", 20);
  return out;
}

/** Platten aufs Bett legen, Werte merken, melden – für beide Fenster */
function insertBird(ps: Panel[], store: Store, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, store);
  const bed = bedSizeMm();
  const pos = layout(ps, 5, Math.max(bed.w - 20, Math.max(...ps.map(p => p.w))));
  const toW = (i: number, pts: { x: number; y: number }[]) => pts.map(q => ({ x: (10 + pos[i].x + q.x) * MM_TO_PIXEL, y: (10 + pos[i].y + q.y) * MM_TO_PIXEL }));
  const made: any[] = [];
  ps.forEach((p, i) => {
    // Platte + ihre Löcher als Gruppe – sie bewegen sich zusammen
    const extra = p.holes?.length ? { source: t("bh.title"), groupId: "bird-" + Math.random().toString(36).slice(2, 10) } : { source: t("bh.title") };
    made.push(createPolyline(toW(i, p.pts), true, "outside", extra));
    for (const hl of p.holes || []) made.push(createPolyline(toW(i, hl), true, "inside", extra));
  });
  const st = app();
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
  log(t("bh.done", { n: ps.length }));
  done();
}

export function openBirdhouseDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/bh.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    let view = "2d";
    try { if (localStorage.getItem(VIEW_KEY) === "3d") view = "3d"; } catch { /* egal */ }
    // die 3D-Ansicht zeichnet weiter box3d.ts – das Rust-Fenster gibt nur die Leinwand und die Platten
    const host = {
      mk3d: (canvas: HTMLCanvasElement) => {
        const v = new Box3DView(canvas);
        return (json: string, th: number, explode: number) => v.setPanels(JSON.parse(json), th, explode);
      },
      saveView: (mode: string) => { try { localStorage.setItem(VIEW_KEY, mode); } catch { /* egal */ } },
    };
    ui!.open_birdhouse_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), view, host, (json: string) => {
      const { store, r } = JSON.parse(json) as { store: Store; r: Panel[] };
      if (!r.length) return;
      insertBird(r, store, log, done);
    });
  }));
}
