/**
 * WERKZEUG-ZEICHNUNG (SVG) – wie die Bilder in Estlcams Werkzeug-Dialog
 *
 *   toolSideSvg  – Seitenansicht maßstäblich: Schaft, Schneiden mit Spiral-Richtung,
 *                  Spitze je nach Art (flach, Kugel, Eckenradius, V, Bohrerspitze …),
 *                  auf Wunsch mit Bemaßung (Ø, Schneidenlänge, Winkel, Schaft).
 *                  Der Fräser selbst ist ein gerechnetes Bild wie ein Foto (toolRender.ts: Spannuten, blankes Metall,
 *                  Farbe der Beschichtung); die Werkzeug-Farbe (accent) erscheint als Ring am Schaft.
 *                  Ohne Bildschirm (Tests) wird er wie früher mit Linien gezeichnet.
 *   toolEndSvg   – Draufsicht von unten: man sieht, wie viele Schneiden der Fräser hat
 *   toolIconSvg  – kleines Bild für Listen und Knöpfe
 *
 * Gezeichnet wird in Rust (src-wasm/toolsvg.rs, Umriss toolprofile.rs); hier nur das Einsetzen des Fotos.
 */

export type ToolType = "endmill" | "ball" | "bullnose" | "vbit" | "chamfer" | "countersink" | "drill" | "spotdrill" | "reamer" | "facemill" | "threadmill" | "taper";
export type Helix = "up" | "down" | "compression" | "straight";
import type { Coating } from "./toolCoating";
import { toolImageTag } from "./toolRender.ts";
import { rustNow } from "./wasm/rustNow.ts";

/** Die Maße, die man zum Zeichnen braucht (Teil von MillingTool) */
export interface ToolGeom {
  type: ToolType;
  diameter: number;   // Schneiden-Ø (bei V/Fase/Senker: größter Ø)
  shankDia: number;   // Schaft-Ø
  fluteLen: number;   // Schneidenlänge
  length: number;     // Gesamtlänge
  flutes: number;     // Anzahl Schneiden
  helix: Helix;
  angle: number;      // Spitzenwinkel (V, Fase, Senker, Bohrer); konisch: ganzer Kegelwinkel (beide Seiten)
  tipDia: number;     // Spitzen-Ø (V-Stichel/Fase); konisch: Ø der Kugelspitze
  cornerR: number;    // Eckenradius (Torusfräser)
  pitch?: number;     // Steigung (Gewindefräser), z. B. 1 für M6
  threadSingle?: boolean; // Einzahn-Gewindefräser: ein Zahn unten, schneidet jede Steigung
  neckDia?: number;   // Hals-Ø hinter dem Zahn (Einzahn), fluteLen = Schulterlänge (Ausladung)
  coating?: Coating;  // Beschichtung – nur für die Farbe im Bild
}

type P = [number, number];
let uid = 0;

/** Höhe des kegeligen Teils bei V/Fase/Senker/Bohrer (in mm) – aus Rust (toolprofile.rs); ohne Antwort 0 */
export function coneHeight(g: ToolGeom): number {
  return profileRust(g)?.cone ?? 0;
}

type Profile = { cut: P[]; all: P[]; top: number; total: number };
const GEOM_NUMS = ["diameter", "shankDia", "fluteLen", "length", "angle", "tipDia", "cornerR", "pitch", "neckDia"] as const;

/**
 * Umriss aus Rust (src-wasm/toolprofile.rs); null = keine Antwort oder Maße, die JSON nicht tragen kann
 * (NaN/Unendlich/Text, z. B. ein leeres Feld beim Tippen) – dann zeigt das Bild einen kleinen Platzhalter
 */
export function profileRust(g: ToolGeom): (Profile & { cone: number }) | null {
  const send: Record<string, unknown> = { type: g.type, threadSingle: !!g.threadSingle };
  for (const k of GEOM_NUMS) {
    const v = g[k];
    if (v === undefined) continue;
    if (typeof v !== "number" || !Number.isFinite(v)) return null;
    send[k] = v;
  }
  const r = rustNow<Profile & { cone: number }>("tool_profile", { g: send });
  const ok = (v: unknown) => typeof v === "number";
  const pts = (a: unknown) => Array.isArray(a) && a.length > 0 && a.every(p => Array.isArray(p) && ok(p[0]) && ok(p[1]));
  return r && pts(r.cut) && pts(r.all) && ok(r.top) && ok(r.total) && ok(r.cone) ? r : null;
}

export interface SideOpts { w: number; h: number; dims?: boolean; accent?: string; t?: (k: string) => string }

interface SvgAnswer { pic: { cut: P[]; rest: P[]; ring: [number, number, number] | null; view: "side" | "end"; frame: [number, number, number, number]; w: number; h: number; attrs: string } | null; photo: [string, string]; drawn: string }
/** Zeichnung aus Rust (src-wasm/toolsvg.rs): mit dem Bild wie ein Foto, ohne Zeichenfläche (Tests) mit Linien; ohne Antwort leer */
function svg(g: ToolGeom, a: Record<string, unknown>): string {
  const r = rustNow<SvgAnswer>("tool_svg", { ...a, g });
  if (!r || typeof r.drawn !== "string") { console.warn("tool_svg: no answer from Rust (WebAssembly)"); return ""; }
  const p = r.pic, [x0, x1, y0, y1] = p?.frame ?? [0, 0, 0, 0];
  const photo = p && toolImageTag({ g, cut: p.cut, rest: p.rest, ring: p.ring ?? undefined }, p.view, { x0, x1, y0, y1 }, p.w, p.h, p.attrs);
  return photo ? r.photo.join(photo) : r.drawn;
}

/** Seitenansicht. Spitze unten, Schaft oben. */
export function toolSideSvg(g: ToolGeom, o: SideOpts): string {
  return svg(g, { view: "side", w: o.w, h: o.h, dims: !!o.dims, accent: o.accent, id: "tg" + (++uid), shank: o.dims ? (o.t ? o.t("tl.g.shankShort") : "tl.g.shankShort") : "" });
}

/** Ansicht von unten: Kreis mit N Schneiden */
export function toolEndSvg(g: ToolGeom, size: number, accent?: string): string {
  return svg(g, { view: "end", size, accent });
}

/** Kleines Bild (ohne Maße) – Proportionen wie ein typisches Werkzeug dieser Art */
export function toolIconSvg(g: ToolGeom, w = 22, h = 40, accent?: string): string {
  return toolSideSvg(g, { w, h, accent });
}
