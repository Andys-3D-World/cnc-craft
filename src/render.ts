/**
 * ZEICHNET DEN ARBEITSBEREICH: Bett, Raster mit Linealen, alle Formen, Maschinen-Fadenkreuz.
 * (Auswahlrahmen, Vorschau usw. kommen aus editor/overlay.ts)
 *
 * Farben je Fräs-Modus: Blau = außen, Gelb = innen, Cyan = Mitte, Rot = Tasche, Grün = ausgewählt
 * Breiter, blasser Streifen = Fräserbreite in der Farbe des Werkzeugs (siehe toolView.ts)
 * LASER-Modus: Farbe = Laser-Ebene; Ebenen mit "Füllen" werden flächig (gerade/ungerade) gefüllt
 * PLASMA-Modus: Streifen = Schnittspalt in Schnitt-Farbe, Punkt = Einstich, Pfeil = Schneidrichtung
 * Material-Platte: rot schraffiert = schon verbraucht; roter Schein = Form liegt darauf (stock.ts)
 */
import { canvasColors, isLight } from "./theme";
import { arcGeometry, shapeBounds } from "./shapeTransform";
import { options } from "./editor/editorState";
import { drawToolBands, drawToolBadges, drawLaserTabs, setTooBig } from "./toolView";
import { isLaser, isLathe, isPlasma, isPlotter } from "./machineMode";
import { cutForShape } from "./plasmaCuts";
import { drawPlasmaLeads } from "./plasmaCam";
import { drawStock, shapeOnUsedArea, hasUsedArea } from "./stock";
import { drawPlace } from "./placesView";
import { drawRack } from "./rackView";
import { layerForShape, layerHasFill, LaserLayer } from "./laserLayers";
import { drawCameraUnderlay } from "./camera/cameraOverlay";
import { drawImageShape } from "./raster/imageShape";
import { materialView, drawMaterialBed, drawMaterialShapes } from "./materialView";
import { isInch, MM_PER_IN } from "./units";

export const liveMachinePos = { x: 0, y: 0, z: 0 };

const MM_TO_PIXEL = 2;

/** Plasma: Schnittspalt als Streifen (auch für die Rust-Ansicht, view2dRust.ts) */
export function plasmaBand(s: any): { diameter: number; color: string } | null {
  const c = cutForShape(s);
  return c ? { diameter: Math.max(c.kerf, 0.3), color: c.color } : null;
}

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

export function drawEverything(
  ctx: CanvasRenderingContext2D,
  canvas: HTMLCanvasElement,
  shapes: any[],
  selectedShapeIds: string[],
  offsetX: number,
  offsetY: number,
  scale: number,
  bare = false, // nur die Zeichnung, durchsichtig (Entwurf in 3D): ohne Grund, Bett, Raster und Lineal
  rustBase = false // Rust hat Grund, Bett, Raster, Bett-Rand und die normalen Formen schon darunter gezeichnet (view2dRust.ts)
) {
  const bedWInput = document.getElementById("bed-w") as HTMLInputElement;
  const bedHInput = document.getElementById("bed-h") as HTMLInputElement;
  const bedW = bedWInput ? parseFloat(bedWInput.value) || 300 : 300;
  const bedH = bedHInput ? parseFloat(bedHInput.value) || 300 : 300;
  const bedHPx = bedH * MM_TO_PIXEL;

  const sx = (x: number) => x * scale + offsetX;
  const sy = (y: number) => (bedHPx - y) * scale + offsetY;

  // 1. Hintergrund
  const tc = canvasColors();
  if (rustBase) ctx.clearRect(0, 0, canvas.width, canvas.height); // durchsichtig: darunter liegt Rusts Bild
  if (!bare) {
  if (!rustBase) {
    ctx.fillStyle = tc.bg;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
  }

  // 2. Bett
  const bx0 = sx(0), by0 = sy(bedHPx), bx1 = sx(bedW * MM_TO_PIXEL), by1 = sy(0);
  if (!rustBase) {
    ctx.fillStyle = tc.bed;
    ctx.fillRect(bx0, by0, bx1 - bx0, by1 - by0);
  }
  // Materialansicht: Oberfläche + Brandfarben statt Raster und Bahn-Farben
  const mat = materialView();
  if (mat) {
    // bei Rust zeichnet Rust die Materialansicht
    if (!rustBase) {
      drawMaterialBed(ctx, bx0, by0, bx1 - bx0, by1 - by0, scale, mat);
      drawMaterialShapes(ctx, shapes, new Set(selectedShapeIds), sx, sy, scale, mat);
      drawCrosshair(ctx, sx, sy);
    }
    return;
  }
  // 2b. Kamerabild (falls eingeschaltet) – liegt unter Raster und Zeichnung
  if (!rustBase) drawCameraUnderlay(ctx, bx0, by0, bx1 - bx0, by1 - by0); // sonst legt Rust das Kamerabild unter

  // 3. Raster: Abstand passt sich dem Zoom an
  const pxPerMm = scale * MM_TO_PIXEL;
  // Zoll gewählt: Raster und Lineal in runden Zoll-Schritten (gerechnet wird weiter in mm)
  const inch = isInch(), unitMm = inch ? MM_PER_IN : 1;
  const steps = (inch ? [0.01, 0.05, 0.1, 0.5, 1, 5, 10, 50] : [0.1, 0.5, 1, 5, 10, 50, 100, 500]).map(s => s * unitMm);
  const minor = steps.find(s => s * pxPerMm >= 8) || steps[steps.length - 1];
  const major = steps.find(s => s >= minor * 5 && s * pxPerMm >= 50) || minor * 10;

  ctx.save();
  ctx.beginPath();
  ctx.rect(bx0, by0, bx1 - bx0, by1 - by0);
  ctx.clip();
  // Sichtbarer Bereich in mm (nur dort Linien zeichnen)
  const visX0 = Math.max(0, -offsetX / pxPerMm), visX1 = Math.min(bedW, (canvas.width - offsetX) / pxPerMm);
  const visY1 = Math.min(bedH, (bedHPx - (0 - offsetY) / scale) / MM_TO_PIXEL);
  const visY0 = Math.max(0, (bedHPx - (canvas.height - offsetY) / scale) / MM_TO_PIXEL);
  const drawGrid = (step: number, color: string) => {
    ctx.strokeStyle = color;
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let mm = Math.ceil(visX0 / step) * step; mm <= visX1 + 1e-9; mm += step) {
      const x = Math.round(sx(mm * MM_TO_PIXEL)) + 0.5;
      ctx.moveTo(x, by0); ctx.lineTo(x, by1);
    }
    for (let mm = Math.ceil(visY0 / step) * step; mm <= visY1 + 1e-9; mm += step) {
      const y = Math.round(sy(mm * MM_TO_PIXEL)) + 0.5;
      ctx.moveTo(bx0, y); ctx.lineTo(bx1, y);
    }
    ctx.stroke();
  };
  if (!rustBase) {
    drawGrid(minor, tc.gridMinor);
    drawGrid(major, tc.gridMajor);
  }
  ctx.restore();

  // 4. Bett-Rand + Nullpunkt
  if (!rustBase) {
    ctx.strokeStyle = "#ff4d4d";
    ctx.lineWidth = 1.5;
    ctx.strokeRect(bx0, by0, bx1 - bx0, by1 - by0);
  }

  // 5. Lineal-Beschriftung (unten und links am Bett) – beim Schalter „Rust“ zeichnet Rust sie
  if (!rustBase) {
  ctx.fillStyle = tc.label;
  ctx.font = "10px monospace";
  ctx.textAlign = "center";
  for (let mm = Math.ceil(visX0 / major) * major; mm <= visX1 + 1e-9; mm += major) {
    const x = sx(mm * MM_TO_PIXEL);
    ctx.fillText(String(+(mm / unitMm).toFixed(inch ? 2 : 1)), x, by1 + 12);
  }
  ctx.textAlign = "right";
  for (let mm = Math.ceil(visY0 / major) * major; mm <= visY1 + 1e-9; mm += major) {
    const y = sy(mm * MM_TO_PIXEL);
    ctx.fillText(String(+(mm / unitMm).toFixed(inch ? 2 : 1)), bx0 - 4, y + 3);
  }
  ctx.textAlign = "left";
  }
  }

  const laser = isLaser();
  const plasma = isPlasma();
  const lathe = isLathe(); // Drehen: die Form ist eine Kontur, keine Fräsbahn

  // 5b. Material-Platte: verbrauchte Fläche (schraffiert) + Plattenumriss
  if (!rustBase) drawStock(ctx, sx, sy, scale); // sonst zeichnet Rust die Platte
  if (!rustBase) { drawPlace(ctx, sx, sy); drawRack(ctx, sx, sy); } // sonst zeichnet Rust Spannplatz und Reihe
  const checkUsed = hasUsedArea();

  // 5c. Bilder (Bildgravur) unter allen Konturen
  if (!rustBase) for (const s of shapes) if (s.type === "image") drawImageShape(ctx, s, sx, sy); // sonst Rust

  // 6a. Fräserbreite unter den Formen (Werkzeug-Ansicht) bzw. Laser-Füllflächen bzw. Plasma-Schnittspalt
  // (Schalter „GPU“: Füllung und Streifen hat Rust gezeichnet – hier nur noch die Haltestege darauf)
  if (laser) { if (!rustBase) drawLaserFills(ctx, shapes, sx, sy, scale); }
  // (bei Rust zeichnet Rust auch die Haltestege – das Fenster nichts mehr davon)
  else if (rustBase) { /* nichts */ }
  else if (plasma) {
    if (options.showTools) drawToolBands(ctx, shapes, sx, sy, scale, plasmaBand);
  }
  else if (options.showTools && !lathe && !isPlotter()) drawToolBands(ctx, shapes.filter((s: any) => !s.noMill), sx, sy, scale);
  // „Werkzeug zu groß“ zeichnet dann Rust (rot gestrichelt)
  if (rustBase) setTooBig([]);

  // 6. Formen
  const selected = new Set(selectedShapeIds);
  ctx.lineJoin = "round";
  ctx.lineCap = "round";
  // Nur Formen im sichtbaren Bereich zeichnen (beim Hineinzoomen in große Zeichnungen viel schneller).
  // Bewusst je Form ein eigener Pfad: ein riesiger gemeinsamer Pfad ist im Browser langsamer (gemessen).
  const view = visibleWorld(canvas, offsetX, offsetY, scale, bedHPx);
  // Rust hat alle Formen schon gezeichnet (auch Sperrzonen, Skizzen und den roten Schein auf verbrauchter Fläche)
  if (!rustBase) for (const shape of shapes) {
    if (!inView(shape, view)) continue;
    const isSel = selected.has(shape.id);
    if (shape.keepOut) {
      // Sperrzone: rot gestrichelt, leicht gefüllt – kein Schnitt
      ctx.beginPath();
      tracePath(ctx, shape, sx, sy, scale);
      ctx.fillStyle = "rgba(255,60,60,0.14)";
      ctx.fill();
      ctx.save();
      ctx.setLineDash([6, 4]);
      ctx.strokeStyle = isSel ? (isLight() ? "#12924f" : "#34d17b") : "#ff4d4d";
      ctx.lineWidth = isSel ? 2.2 : 1.5;
      ctx.stroke();
      ctx.restore();
      continue;
    }
    if (shape.noMill) {
      // Skizze eines 3D-Körpers: grau gestrichelt – wird nicht gefräst (die erzeugten Fräsformen schon)
      ctx.beginPath();
      tracePath(ctx, shape, sx, sy, scale);
      ctx.save();
      ctx.setLineDash([4, 4]);
      ctx.strokeStyle = isSel ? (isLight() ? "#12924f" : "#34d17b") : "rgba(150,150,170,0.85)";
      ctx.lineWidth = isSel ? 2 : 1.2;
      ctx.stroke();
      ctx.restore();
      continue;
    }
    ctx.strokeStyle = isSel ? (isLight() ? "#12924f" : "#34d17b") : laser ? (layerForShape(shape)?.color || "#ff4040") : lathe ? (isLight() ? "#1a6fb5" : "#36b3ff") : modeColor(shape.millingMode);
    ctx.lineWidth = isSel ? 2.2 : 1.5;
    ctx.beginPath();
    tracePath(ctx, shape, sx, sy, scale);
    // liegt auf verbrauchter Fläche -> roter Schein unter der Linie
    if (checkUsed && shapeOnUsedArea(shape)) {
      const keep = { s: ctx.strokeStyle, w: ctx.lineWidth };
      ctx.strokeStyle = "rgba(255,60,60,0.55)";
      ctx.lineWidth = 6;
      ctx.stroke();
      ctx.strokeStyle = keep.s; ctx.lineWidth = keep.w;
    }
    ctx.stroke();
  }

  // 6b. Werkzeug-Marken T1, T2 … (nur wenn mehrere Werkzeuge benutzt werden)
  if (!rustBase && options.showTools && !laser && !plasma && !lathe) drawToolBadges(ctx, shapes, sx, sy);
  // Plasma: Anfahrbahnen, Einstichpunkte, Schneidrichtung; Laser: Haltestege (gelb) auf der Kontur (bei Rust: Rust)
  if (plasma && !rustBase) drawPlasmaLeads(ctx, shapes, sx, sy);
  if (laser && !rustBase) drawLaserTabs(ctx, shapes, sx, sy);

  // 7. Maschinen-Fadenkreuz (bei Rust zeichnet es Rust)
  if (!rustBase) drawCrosshair(ctx, sx, sy);
}

function drawCrosshair(ctx: CanvasRenderingContext2D, sx: (x: number) => number, sy: (y: number) => number) {
  const mx = sx(liveMachinePos.x * MM_TO_PIXEL);
  const my = sy(liveMachinePos.y * MM_TO_PIXEL);
  ctx.strokeStyle = "#ff4d4d";
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.arc(mx, my, 6, 0, Math.PI * 2);
  ctx.moveTo(mx - 12, my); ctx.lineTo(mx + 12, my);
  ctx.moveTo(mx, my - 12); ctx.lineTo(mx, my + 12);
  ctx.stroke();
}

export interface WorldRect { minX: number; minY: number; maxX: number; maxY: number }

/** Sichtbarer Ausschnitt in Welt-Koordinaten (mit etwas Rand für Linienbreite und Fräserbreite) */
export function visibleWorld(canvas: HTMLCanvasElement, offsetX: number, offsetY: number, scale: number, bedHPx: number): WorldRect {
  const m = 40 / scale;
  return {
    minX: -offsetX / scale - m, maxX: (canvas.width - offsetX) / scale + m,
    minY: bedHPx - (canvas.height - offsetY) / scale - m, maxY: bedHPx + offsetY / scale + m
  };
}

/** Liegt die Form (ganz oder teilweise) im Ausschnitt? Unbekannte Formen immer zeichnen */
export function inView(shape: any, r: WorldRect): boolean {
  const b = shapeBounds(shape);
  if (!b) return true;
  // Polylinie ohne gültigen Rahmen (nie berechnet) lieber zeichnen als verlieren
  if (shape.type === "polyline" && !shape.w && !shape.h && shape.points?.length > 1) return true;
  return b.maxX >= r.minX && b.minX <= r.maxX && b.maxY >= r.minY && b.minY <= r.maxY;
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

/**
 * Laser: Füll-Ebenen als halbdurchsichtige Fläche zeigen. Alle geschlossenen Formen einer
 * Ebene bilden EINEN Pfad mit gerade/ungerade-Regel – genau wie beim Lasern (Löcher bleiben frei).
 */
function drawLaserFills(ctx: CanvasRenderingContext2D, shapes: any[], sx: (x: number) => number, sy: (y: number) => number, scale: number) {
  const groups = new Map<LaserLayer, any[]>();
  for (const s of shapes) {
    const l = layerForShape(s);
    if (!l || !layerHasFill(l)) continue;
    if (!groups.has(l)) groups.set(l, []);
    groups.get(l)!.push(s);
  }
  ctx.save();
  ctx.globalAlpha = 0.28;
  for (const [layer, list] of groups) {
    ctx.fillStyle = layer.color;
    ctx.beginPath();
    for (const s of list) {
      if (s.type === "circle") {
        ctx.moveTo(sx(s.x) + Math.abs(s.w) * scale, sy(s.y));
        ctx.arc(sx(s.x), sy(s.y), Math.abs(s.w) * scale, 0, Math.PI * 2);
      } else if (s.type === "polyline" && s.closed && s.points?.length > 2) {
        ctx.moveTo(sx(s.points[0].x), sy(s.points[0].y));
        for (let i = 1; i < s.points.length; i++) ctx.lineTo(sx(s.points[i].x), sy(s.points[i].y));
        ctx.closePath();
      } else if (s.type === "rect") {
        ctx.rect(sx(s.x), sy(s.y + s.h), s.w * scale, s.h * scale);
      }
    }
    ctx.fill("evenodd");
  }
  ctx.restore();
}
