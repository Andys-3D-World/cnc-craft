/**
 * KLEINE HILFEN FÜRS ZEICHNEN. Den Arbeitsbereich selbst (Bett, Raster, Lineal, Formen, Fräserbreite, Laser-Füllung,
 * Plasma-Anfahrten, Platte, Kamerabild, Fadenkreuz) zeichnet Rust über die Grafikkarte (view2dRust.ts, src-ui/lib.rs);
 * die frühere Zeichnung in TypeScript gibt es nicht mehr. Hier bleiben: die Lage der Maschine fürs Fadenkreuz, die Farbe
 * je Fräs-Modus und der Umriss einer Form als Canvas-Pfad (Materialbild, Betten-Vorschau, Zweiseitig).
 */
import { isLight } from "./theme";
import { arcGeometry } from "./shapeTransform";

export const liveMachinePos = { x: 0, y: 0, z: 0 };

/** Farbe je Fräs-Modus: Blau = außen, Gelb = innen, Cyan = Mitte, Rot = Tasche */
export function modeColor(mode: string | undefined): string {
  if (isLight()) {   // heller Grund: kräftigere Farben statt Neon
    if (mode === "inside") return "#d08a00";
    if (mode === "on-line") return "#00a383";
    if (mode === "drill") return "#3c9a00";
  }
  if (mode === "inside") return "#ffc107";
  if (mode === "outside") return "#1e90ff";
  if (mode === "on-line") return "#00ffcc";
  if (mode === "pocket") return "#ff4d4d";
  if (mode === "vcarve") return "#e05cff";
  if (mode === "vplug") return "#ff9f1c";
  if (mode === "drill") return "#7CFC00";
  if (mode === "face") return "#c8a165";
  return "#6d4aff";
}

/** Umriss einer Form als Pfad anlegen (ohne beginPath/stroke) */
export function tracePath(ctx: CanvasRenderingContext2D, shape: any, sx: (x: number) => number, sy: (y: number) => number, scale: number) {
  if ((shape.type === "polyline" || shape.type === "image") && shape.points?.length > 1) {
    const pts = shape.points;
    let lx = sx(pts[0].x), ly = sy(pts[0].y);
    ctx.moveTo(lx, ly);
    // Punkte, die auf dem Bildschirm weniger als ein halbes Pixel auseinander liegen, überspringen:
    // sieht gleich aus, spart bei fein aufgelösten Konturen (STL-Schnitt, Bild nachgezeichnet) sehr viel Zeit
    const last = pts.length - 1;
    for (let i = 1; i < last; i++) {
      const x = sx(pts[i].x), y = sy(pts[i].y);
      if (Math.abs(x - lx) < 0.5 && Math.abs(y - ly) < 0.5) continue;
      ctx.lineTo(x, y); lx = x; ly = y;
    }
    ctx.lineTo(sx(pts[last].x), sy(pts[last].y));
    if (shape.closed || shape.type === "image") ctx.closePath();
  } else if (shape.type === "line") {
    ctx.moveTo(sx(shape.x), sy(shape.y));
    ctx.lineTo(sx(shape.x + shape.w), sy(shape.y + shape.h));
  } else if (shape.type === "circle") {
    ctx.moveTo(sx(shape.x) + Math.abs(shape.w) * scale, sy(shape.y));
    ctx.arc(sx(shape.x), sy(shape.y), Math.abs(shape.w) * scale, 0, Math.PI * 2);
  } else if (shape.type === "arc") {
    const g = arcGeometry(shape);
    if (g) {
      // eigener Startpunkt, damit der Bogen in einem gemeinsamen Pfad nicht mit der vorigen Form verbunden wird
      ctx.moveTo(sx(g.cx) + g.r * scale * Math.cos(-g.start), sy(g.cy) + g.r * scale * Math.sin(-g.start));
      // Bildschirm-Y ist gespiegelt -> Winkel umdrehen
      ctx.arc(sx(g.cx), sy(g.cy), g.r * scale, -g.start, -(g.start + g.sweep), !g.clockwise);
    }
  } else if (shape.type === "rect") {
    ctx.rect(sx(shape.x), sy(shape.y + shape.h), shape.w * scale, shape.h * scale);
  }
}
