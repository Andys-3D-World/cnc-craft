/** SPANNPLATZ auf der Zeichenfläche: feste Ecke und (beim Schraubstock) die Backen. Nur Anzeige */
import { isLathe } from "./machineMode";
import { rotary } from "./rotary";
import { twoSidedOn } from "./editor/beds";
import { getStock } from "./stock";
import { type Rect } from "./places";
import { placeView } from "./placesRust";
import { activePlace } from "./placesStore";
import { isLight } from "./theme";
import { MM_TO_PIXEL } from "./shapeTransform";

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

export function drawPlace(ctx: CanvasRenderingContext2D, sx: (x: number) => number, sy: (y: number) => number) {
  const d = placeDeco();
  if (!d) return;
  const X = (mm: number) => sx(mm * MM_TO_PIXEL), Y = (mm: number) => sy(mm * MM_TO_PIXEL);
  ctx.save();
  for (const r of d.jaws) {
    const fixed = r.fixed;
    ctx.fillStyle = fixed ? "rgba(120,130,145,0.45)" : "rgba(120,130,145,0.22)";
    ctx.strokeStyle = d.jaw;
    ctx.setLineDash(fixed ? [] : [5, 4]);
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    ctx.rect(X(r.x), Y(r.y + r.h), X(r.x + r.w) - X(r.x), Y(r.y) - Y(r.y + r.h));
    ctx.fill(); ctx.stroke();
  }
  // feste Ecke: Anschlag-Winkel nach außen, Kreuz und Name
  const cx = X(d.cx), cy = Y(d.cy), ox = d.ox, oy = d.oy;
  ctx.setLineDash([]);
  ctx.strokeStyle = d.line; ctx.fillStyle = d.line; ctx.lineWidth = 2.5;
  ctx.beginPath();
  ctx.moveTo(cx + ox * 4 - ox * 26, cy + oy * 4); ctx.lineTo(cx + ox * 4, cy + oy * 4); ctx.lineTo(cx + ox * 4, cy + oy * 4 - oy * 26);
  ctx.stroke();
  ctx.beginPath(); ctx.arc(cx, cy, 4, 0, 2 * Math.PI); ctx.fill();
  ctx.font = "600 12px sans-serif";
  ctx.textAlign = ox > 0 ? "right" : "left"; // zur Mitte hin, damit der Name im Bild bleibt
  ctx.textBaseline = oy < 0 ? "bottom" : "top";
  ctx.fillText(d.name, cx, cy + oy * 10);
  ctx.restore();
}
