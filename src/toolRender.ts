/**
 * WERKZEUG-BILD wie ein Foto – für die Werkzeug-Bibliothek (toolGraphics.ts)
 *
 * Derselbe 3D-Körper wie in der Simulation (Spannuten, Kern, Drall) wird ohne Grafikkarte gerechnet: genau von der
 * Seite (oder von unten), ohne Perspektive – deshalb bleibt das Bild maßstäblich und die Maßpfeile der Zeichnung passen
 * weiter. Heraus kommt ein kleines Bild (PNG als Text), das in die SVG-Zeichnung gelegt wird.
 *
 * Gerechnet wird nur in Rust (src-tauri/src/toolmesh.rs, sofort über toolRust.ts). Ein Bild kostet wenige
 * Millisekunden und wird gemerkt (gleiche Maße + gleiche Größe = gleiches Bild).
 * Ohne Bildschirm (Tests) oder ohne Antwort gibt es kein Bild – dann zeichnet toolGraphics.ts wie früher mit Linien.
 */
import type { ToolGeom } from "./toolGraphics";
import { rustPictureNow, toolJob } from "./toolRust.ts";

type Pt = [number, number];
type RGB = [number, number, number];

export interface Frame { x0: number; x1: number; y0: number; y1: number }

const cache = new Map<string, string>();

/** Was gezeichnet wird: Werkzeug, Schneiden-Umriss (Spitze bei 0), Rest bis oben, auf Wunsch der Farbring */
export interface PictureSpec { g: ToolGeom; cut: Pt[]; rest: Pt[]; ring?: RGB }

function toUrl(px: Uint8ClampedArray, W: number, H: number): string | null {
  const c = document.createElement("canvas");
  c.width = W; c.height = H;
  const ctx = c.getContext("2d");
  if (!ctx) return null;
  const img = ctx.createImageData(W, H);
  img.data.set(px);
  ctx.putImageData(img, 0, 0);
  return c.toDataURL("image/png");
}

/**
 * Fertiges <image …/> für eine SVG-Zeichnung. wPx × hPx = Größe auf dem Bildschirm; gerechnet wird feiner,
 * damit die Kanten glatt sind. attrs = Lage und Größe (x, y, width, height …).
 * null = hier gibt es keine Zeichenfläche (Tests) oder Rust hat kein Bild geliefert.
 */
export function toolImageTag(spec: PictureSpec, view: "side" | "end", f: Frame, wPx: number, hPx: number, attrs: string): string | null {
  if (typeof document === "undefined" || !(wPx > 0) || !(hPx > 0)) return null;
  const k = Math.max(1, Math.min(3, 900 / Math.max(wPx, hPx)));
  const W = Math.max(2, Math.round(wPx * k)), H = Math.max(2, Math.round(hPx * k));
  const tool = toolJob(spec.g), ring = spec.ring ?? null;
  const id = JSON.stringify([view, W, H, f, tool, spec.cut, spec.rest, ring]);
  const hit = cache.get(id);
  if (hit) return `<image href="${hit}" ${attrs}/>`;
  const px = rustPictureNow({ tool, cut: spec.cut, rest: spec.rest, ring, view, frame: [f.x0, f.x1, f.y0, f.y1], w: W, h: H });
  const url = px ? toUrl(px, W, H) : null;
  if (!url) return null;
  if (cache.size > 300) cache.clear();
  cache.set(id, url);
  return `<image href="${url}" ${attrs}/>`;
}
