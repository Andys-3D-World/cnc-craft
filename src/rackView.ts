/** WERKZEUGREIHE und Längensensor auf der Zeichenfläche (Anzeige) und als Sperrzone – Rechnung in magazine.ts */
import { t } from "./i18n/i18n";
import { app } from "./editor/editorState";
import { checkpoint } from "./editor/history";
import { rackBox, rackLook } from "./magazine";
import { magazine, rackOn } from "./magazineStore";
import { drawingZero } from "./drawingZero";
import { probeSettings } from "./probe";
import { getTool, toolColor } from "./toolLibrary";
import { KEEP_MARGIN } from "./keepOut";
import { rotary } from "./rotary";
import { isLight } from "./theme";
import { fmtLenU } from "./units";
import { MM_TO_PIXEL, createPolyline, makeRectPoints } from "./shapeTransform";

export interface RackPart { n: number; x: number; y: number; size: number; top: number; dia: number; color: string; inSpindle: boolean; flutes?: number }

/** Lage der Reihe aus Rust (null = Magazin aus, Nullpunkt unbekannt oder noch kein Platz eingetragen) */
function look() {
  if (!rackOn() || rotary.on) return null;
  const z = drawingZero(), m = magazine(), l = z && rackLook(m, z);
  return l ? { z: z!, m, l } : null;
}

/** Plätze in Zeichnungs-Koordinaten (leer = Magazin aus oder Nullpunkt unbekannt) */
export function rackParts(): RackPart[] { return partsOf(look()); }
function partsOf(k: ReturnType<typeof look>): RackPart[] {
  if (!k) return [];
  const { m, l } = k;
  return m.slots.filter(s => s.set).map((s, i) => {
    const tl = s.toolId ? getTool(s.toolId) : null, out = m.inSpindle === s.n;
    return { n: s.n, x: l.slots[i].x, y: l.slots[i].y, size: m.size, top: m.top, dia: tl?.diameter || 0, color: tl && !out ? toolColor(tl) : "", inSpindle: out, flutes: tl?.flutes };
  });
}

/** Werkzeug-Reihe für Rust (view2dRust.ts): Rahmen, Plätze, Einfahrten, Überschrift, Längensensor (mm) und Farben – oder null */
export function rackDeco(): any {
  const k = look();
  if (!k) return null;
  const { z, l } = k, light = isLight();
  const b = l.box, wide = l.wide;
  const sensor = probeSettings.sensorSet && probeSettings.tcMode === 1
    ? { x: probeSettings.sx - z.x, y: probeSettings.sy - z.y, label: t("mag.sensor") } : null;
  return {
    box: [b.x0, b.y0, b.x1, b.y1], wide: wide ? [wide.x0, wide.y0, wide.x1, wide.y1] : null,
    parts: partsOf(k).map((p, i) => ({ n: p.n, x: p.x, y: p.y, size: p.size, dia: p.dia, color: p.color, flutes: p.flutes || 2, arrow: l.slots[i].arrow })),
    title: t("mag.title"), sensor,
    line: light ? "#5b6472" : "#9aa5b5",
    num: light ? "#22262c" : "#f0f2f5",
    halo: light ? "rgba(255,255,255,0.85)" : "rgba(15,17,21,0.85)"
  };
}

/** Reihe als Sperrzone in die Zeichnung: Eilfahrten darüber werden angehoben. Eine früher eingefügte wird ersetzt */
export function insertRackZone(log: (s: string) => void) {
  const z = drawingZero(), m = magazine(), b = z && rackBox(m, z, true);
  if (!b) { log(t("mag.notShown")); return; }
  const k = MM_TO_PIXEL;
  const sh: any = createPolyline(makeRectPoints(b.x0 * k, b.y0 * k, b.x1 * k, b.y1 * k), true, "outside");
  sh.keepOut = { height: m.top, margin: KEEP_MARGIN };
  sh.rackZone = true;
  const st = app();
  st.shapes = [...st.shapes.filter((s: any) => !s.rackZone), sh];
  st.selectedShapeIds = [];
  checkpoint();
  window.dispatchEvent(new Event("cnc-redraw"));
  log(t("mag.zoneDone", { z: fmtLenU(m.top + KEEP_MARGIN) }));
}
