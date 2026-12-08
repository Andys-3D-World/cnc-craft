/** SPANNPLATZ auf der Zeichenfläche: feste Ecke und (beim Schraubstock) die Backen. Nur Anzeige */
import { isLathe } from "./machineMode";
import { rotary } from "./rotary";
import { twoSidedOn } from "./editor/beds";
import { getStock } from "./stock";
import { type Rect } from "./places";
import { placeView } from "./placesRust";
import { activePlace } from "./placesStore";
import { isLight } from "./theme";

/** Spannplatz für die Anzeige: Backen und feste Ecke (mm), Richtung nach außen (Bildschirm), Name, Farben – oder null */
export function placeDeco(): { jaws: (Rect & { fixed: boolean })[]; cx: number; cy: number; ox: number; oy: number; name: string; line: string; jaw: string } | null {
  if (isLathe() || rotary.on || twoSidedOn()) return null;
  const p = activePlace();
  if (!p) return null;
  const s = getStock(), v = placeView(p, s);
  if (!v) return null;
  const j = v.jaws;
  return {
    jaws: j ? [{ ...j.fixed, fixed: true }, { ...j.moving, fixed: false }] : [],
    cx: v.corner.x, cy: v.corner.y,
    ox: p.corner[1] === "r" ? 1 : -1, oy: p.corner[0] === "t" ? -1 : 1, // nach außen (Bildschirm)
    name: p.name,
    line: isLight() ? "#0b6b78" : "#3fd0e0",
    jaw: isLight() ? "#5b6472" : "#9aa5b5"
  };
}
