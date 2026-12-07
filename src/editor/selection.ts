/**
 * AUSWAHL: Anklicken, Auswahlrahmen, Gruppen, Griffe zum Skalieren/Drehen.
 *
 * Wie in LightBurn:
 *   - Klick wählt eine Form (bzw. die ganze Gruppe). Shift+Klick = hinzufügen/entfernen.
 *   - Alt+Klick wählt nur das einzelne Element aus einer Gruppe.
 *   - Rahmen von LINKS nach RECHTS: nur Formen, die ganz im Rahmen liegen.
 *   - Rahmen von RECHTS nach LINKS: alle Formen, die der Rahmen berührt.
 *
 * Die Rechnungen laufen in Rust (src-ui/selst.rs). Hier bleiben die Typen, die Griff-Konstanten und die Brücke.
 */
import { app, toScreen, screenDist } from "./editorState";
import { Bounds, Pt, distanceToShape, groupBounds, shapeBounds, shapeToPaths } from "../shapeTransform";
import { rustUiNow } from "../rustUi";

const CLICK_PX = 7;

// erst beim ersten Aufruf bauen: viele Module laden einander
function host() {
  return { app, toScreen, screenDist, distanceToShape, groupBounds, shapeBounds, shapeToPaths };
}
let told = false;
function ui(): any | null {
  const u = rustUiNow();
  if (u && !told) { told = true; u.sel_host(host()); }
  return u;
}

export function selectedShapes(): any[] { return ui()?.sel_shapes() ?? []; }
export function selectionBounds(): Bounds | null { return ui()?.sel_bounds() ?? null; }
/** Liefert die Form unter der Maus (nächste Kontur innerhalb der Klick-Toleranz) */
export function hitTest(wx: number, wy: number, tolPx = CLICK_PX): any | null { return ui()?.sel_hit(wx, wy, tolPx) ?? null; }
/** Erweitert IDs um alle Mitglieder derselben Gruppen */
export function withGroupMembers(ids: string[]): string[] { return ui()?.sel_with_groups(ids) ?? [...ids]; }
/** Klick-Auswahl. single = nur dieses Element (Alt), toggle = Shift */
export function clickSelect(shape: any | null, toggle: boolean, single: boolean) { ui()?.sel_click(shape, !!toggle, !!single); }
/** Rahmen-Auswahl in Welt-Koordinaten */
export function boxSelect(a: Pt, b: Pt, crossing: boolean, add: boolean) { ui()?.sel_box(a, b, !!crossing, !!add); }

// =====================================================================
// GRIFFE (Skalieren an 8 Punkten + Drehen oben)
// =====================================================================

export type HandleName = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w" | "rotate";

export interface Handle { name: HandleName; sx: number; sy: number; }

export const HANDLE_SIZE = 8;
export const ROTATE_OFFSET = 26;

/** Griffe in Bildschirm-Koordinaten für die aktuelle Auswahl */
export function selectionHandles(): Handle[] { return ui()?.sel_handles() ?? []; }
export function handleAt(sx: number, sy: number): Handle | null { return ui()?.sel_handle_at(sx, sy) ?? null; }
/** Liegt der Bildschirmpunkt im Auswahlrahmen? */
export function insideSelectionBox(sx: number, sy: number): boolean { return !!ui()?.sel_inside_box(sx, sy); }

export const HANDLE_CURSORS: Record<HandleName, string> = {
  nw: "nwse-resize", se: "nwse-resize", ne: "nesw-resize", sw: "nesw-resize",
  n: "ns-resize", s: "ns-resize", e: "ew-resize", w: "ew-resize", rotate: "grab"
};
