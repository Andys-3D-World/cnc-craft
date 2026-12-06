/**
 * BOX-GENERATOR – Fenster: Maße eingeben, Vorschau, Platten aufs Bett legen. Die Geometrie entsteht in box.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { createPolyline, MM_TO_PIXEL } from "../shapeTransform";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { BOX_TYPES, type BoxOptions, type Panel } from "../box";
import { Box3DView } from "./box3d";


const KEY = "cnc_craft_box";
const VIEW_KEY = "cnc_craft_box_view"; // Vorschau: "2d" (Platten) oder "3d" (fertige Kiste)
const DEF: BoxOptions = { w: 100, d: 80, h: 50, inner: false, t: 3, finger: 9, lid: true, kerf: 0.1, type: "closed", nx: 1, ny: 2, overhang: 5, shelves: 2, radius: 15, sides: 6, tool: 0 };

function loadBox(): BoxOptions {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: any = { ...DEF };
    for (const k of ["w", "d", "h", "t", "finger", "kerf", "nx", "ny", "overhang", "shelves", "radius", "sides", "tool"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    for (const k of ["inner", "lid"] as const) if (typeof s[k] === "boolean") o[k] = s[k];
    o.type = BOX_TYPES.includes(s.type) ? s.type : (o.lid ? "closed" : "open");
    return o;
  } catch { return { ...DEF }; }
}

/** Platten nebeneinander (Reihen) – Rückgabe: Rechtecke der Lage in mm */
export function layout(panels: { w: number; h: number }[], gap: number, maxW: number): { x: number; y: number }[] {
  const pos: { x: number; y: number }[] = [];
  let x = 0, y = 0, rowH = 0;
  for (const p of panels) {
    if (x > 0 && x + p.w > maxW) { x = 0; y += rowH + gap; rowH = 0; }
    pos.push({ x, y });
    x += p.w + gap; rowH = Math.max(rowH, p.h);
  }
  return pos;
}

/** 2D-Vorschau: alle Platten nebeneinander (Bezeichnungen sind eigene Übersetzungen) */
export function panelsPreview(svg: SVGSVGElement, ps: Panel[], rowW: number) {
  const pos = layout(ps, 4, rowW);
  let W = 0, H = 0;
  ps.forEach((p, i) => { W = Math.max(W, pos[i].x + p.w); H = Math.max(H, pos[i].y + p.h); });
  svg.setAttribute("viewBox", `-2 -2 ${W + 4} ${H + 4}`);
  svg.innerHTML = ps.map((p, i) => {
    const ring = (pts: { x: number; y: number }[]) => pts.map((q, k) => `${k ? "L" : "M"}${(pos[i].x + q.x).toFixed(2)},${(pos[i].y + p.h - q.y).toFixed(2)}`).join("") + "Z";
    const d = ring(p.pts) + (p.holes || []).map(ring).join("");
    const ln = (p.lines || []).map(l => ring(l).slice(0, -1)).join("");
    return `<path d="${d}" fill-rule="evenodd" class="box-panel"/>${ln ? `<path d="${ln}" class="box-cut"/>` : ""}<text x="${pos[i].x + p.w / 2}" y="${pos[i].y + p.h / 2}" class="box-lbl" style="font-size:${Math.max(4, Math.min(p.w, p.h) / 6)}px">${t("box.p." + p.name)}</text>`;
  }).join("");
}

/** Platten aufs Bett legen: Platte + ihre Ausschnitte als Gruppe – sie bewegen sich zusammen */
export function panelsToBed(ps: Panel[], source: string) {
  const bed = bedSizeMm();
  const pos = layout(ps, 5, Math.max(bed.w - 20, Math.max(...ps.map(p => p.w))));
  const st = app();
  const toW = (i: number, pts: { x: number; y: number }[]) => pts.map(q => ({ x: (10 + pos[i].x + q.x) * MM_TO_PIXEL, y: (10 + pos[i].y + q.y) * MM_TO_PIXEL }));
  const made: any[] = [];
  ps.forEach((p, i) => {
    const gid = p.holes?.length || p.lines?.length ? "box-" + Math.random().toString(36).slice(2, 10) : undefined;
    const extra = gid ? { source, groupId: gid } : { source };
    made.push(createPolyline(toW(i, p.pts), true, "outside", extra));
    for (const hl of p.holes || []) made.push(createPolyline(toW(i, hl), true, "inside", extra));
    for (const ln of p.lines || []) made.push(createPolyline(toW(i, ln), false, "on-line", extra));
  });
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}

/** Texte für das Fenster in Rust (src-ui/boxw.rs), schon übersetzt – alle box.*-Texte */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("box."), "fbx.err.toolThick", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("boxgen", 20);
  return out;
}

/** Platten einfügen, Werte merken, melden – für beide Fenster */
function insertBox(ps: Panel[], b: BoxOptions, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, b);
  panelsToBed(ps, t("box.title"));
  log(t("box.done", { n: ps.length }));
  done();
}

export function openBoxDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/boxw.rs)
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
    ui!.open_box_dialog(JSON.stringify(rustTexts()), JSON.stringify(loadBox()), view, host, (json: string) => {
      const { o, r } = JSON.parse(json) as { o: BoxOptions; r: Panel[] };
      if (!r.length) return;
      insertBox(r, o, log, done);
    });
  }));
}
