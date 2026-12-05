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
 * Alles ohne Bibliothek – funktioniert in der App und im Test-Browser.
 */

export type ToolType = "endmill" | "ball" | "bullnose" | "vbit" | "chamfer" | "countersink" | "drill" | "spotdrill" | "reamer" | "facemill" | "threadmill" | "taper";
export type Helix = "up" | "down" | "compression" | "straight";
import type { Coating } from "./toolCoating";
import { toolImageTag, type PictureSpec } from "./toolRender.ts";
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
const n = (v: number) => (Math.round(v * 100) / 100).toString();
const fmt = (v: number) => (Math.round(v * 1000) / 1000).toString();
let uid = 0;

/**
 * KONISCHER FRÄSER: Höhe der Schneide über der Spitze im Abstand r von der Mitte –
 * erst die Kugelspitze, dann ohne Absatz der Kegel (gleiche Rechnung wie taper_h in cam3d.rs)
 */
export function taperHeight(g: Pick<ToolGeom, "diameter" | "angle" | "tipDia">, r: number): number {
  const R = g.diameter / 2, tip = Math.min(R, Math.max(0, g.tipDia / 2));
  const half = Math.max(0.25, Math.min(85, g.angle / 2)) * Math.PI / 180;
  const rt = tip * Math.cos(half);
  return r <= rt ? tip - Math.sqrt(Math.max(0, tip * tip - r * r)) : tip - tip * Math.sin(half) + (r - rt) / Math.tan(half);
}

/** Höhe des kegeligen Teils bei V/Fase/Senker/Bohrer (in mm) – aus Rust (toolprofile.rs), sonst hier gerechnet */
export function coneHeight(g: ToolGeom): number {
  return profileRust(g)?.cone ?? coneHeightTs(g);
}

export function coneHeightTs(g: ToolGeom): number {
  const R = g.diameter / 2;
  const half = Math.max(1, Math.min(179, g.angle)) / 2 * Math.PI / 180;
  if (g.type === "vbit" || g.type === "chamfer" || g.type === "countersink") return Math.max(0, (R - g.tipDia / 2)) / Math.tan(half);
  if (g.type === "drill" || g.type === "spotdrill") return R / Math.tan(half);
  if (g.type === "taper") return taperHeight(g, R);
  return 0;
}

/** Rechte Hälfte der Schneiden-Kontur, von der Spitze (y = 0) bis oben an die Schneiden */
function cutterProfile(g: ToolGeom): { pts: P[]; top: number } {
  const R = g.diameter / 2;
  const pts: P[] = [];
  let top = Math.max(g.fluteLen, 0.1);
  switch (g.type) {
    case "ball": {
      for (let i = 0; i <= 12; i++) { const a = i / 12 * Math.PI / 2; pts.push([R * Math.sin(a), R - R * Math.cos(a)]); }
      top = Math.max(top, R);
      pts.push([R, top]);
      break;
    }
    case "bullnose": {
      const r = Math.min(Math.max(g.cornerR, 0), R);
      pts.push([0, 0], [R - r, 0]);
      for (let i = 1; i <= 8; i++) { const a = i / 8 * Math.PI / 2; pts.push([R - r + r * Math.sin(a), r - r * Math.cos(a)]); }
      top = Math.max(top, r);
      pts.push([R, top]);
      break;
    }
    case "vbit": case "chamfer": case "countersink": {
      const h = coneHeightTs(g);
      pts.push([0, 0], [g.tipDia / 2, 0], [R, h]);
      top = Math.max(top, h);
      if (top > h + 1e-6) pts.push([R, top]);
      break;
    }
    case "taper": {
      const h = coneHeightTs(g), tip = Math.min(R, Math.max(0, g.tipDia / 2));
      const rt = tip * Math.cos(Math.max(0.25, Math.min(85, g.angle / 2)) * Math.PI / 180);
      if (rt > 1e-6) for (let i = 0; i <= 8; i++) { const x = rt * Math.sin(i / 8 * Math.PI / 2); pts.push([x, taperHeight(g, x)]); }
      else pts.push([0, 0]);
      pts.push([R, h]);
      top = Math.max(top, h);
      if (top > h + 1e-6) pts.push([R, top]);
      break;
    }
    case "drill": case "spotdrill": {
      const h = coneHeightTs(g);
      pts.push([0, 0], [R, h]);
      top = Math.max(top, h);
      pts.push([R, top]);
      break;
    }
    case "threadmill": {
      if (g.threadSingle) {
        // Einzahn: ein 60°-Zahn unten, darüber der dünnere Hals bis zur Schulterlänge (siehe fullProfile)
        const Rn = Math.min(R * 0.95, Math.max(R * 0.3, (g.neckDia || R * 1.4) / 2));
        const h = (R - Rn) * Math.tan(Math.max(10, Math.min(170, g.angle || 60)) / 2 * Math.PI / 180) * 2;
        pts.push([0, 0], [Rn, 0], [R, h / 2], [Rn, h]);
        top = h;
        break;
      }
      // Zähne wie ein Gewinde: Flankenwinkel = angle (meist 60°), Zahnhöhe aus der Steigung
      const P = Math.max(0.2, g.pitch || 1);
      const half = Math.max(10, Math.min(170, g.angle || 60)) / 2 * Math.PI / 180;
      const Ri = Math.max(R * 0.35, R - (P / 2) / Math.tan(half));
      const teeth = Math.max(1, Math.floor(Math.max(g.fluteLen, P) / P));
      pts.push([0, 0], [Ri, 0]);
      for (let k = 0; k < teeth && k < 60; k++) pts.push([R, k * P + P / 2], [Ri, (k + 1) * P]);
      top = Math.max(top, teeth * P);
      if (top > teeth * P + 1e-6) pts.push([Ri, top]);
      break;
    }
    default: // endmill, facemill, reamer
      pts.push([0, 0], [R, 0], [R, top]);
  }
  return { pts, top };
}

type Profile = { cut: P[]; all: P[]; top: number; total: number };
const GEOM_NUMS = ["diameter", "shankDia", "fluteLen", "length", "angle", "tipDia", "cornerR", "pitch", "neckDia"] as const;

/**
 * Umriss aus Rust (src-wasm/toolprofile.rs, gleiche Rechnung Zahl für Zahl); null = nicht geladen oder Maße, die JSON
 * nicht tragen kann (NaN/Unendlich/Text) – dann rechnet das Fenster selbst (fullProfileTs)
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

/** Komplette rechte Hälfte (Schneiden + Übergang + Schaft) */
function fullProfile(g: ToolGeom): Profile {
  return profileRust(g) ?? fullProfileTs(g);
}

/** dieselbe Rechnung in TypeScript (Vorschau ohne WebAssembly, Tests) */
export function fullProfileTs(g: ToolGeom): Profile {
  const { pts, top } = cutterProfile(g);
  const R = g.diameter / 2, Rs = Math.max(0.1, g.shankDia / 2);
  const conical = g.type === "vbit" || g.type === "chamfer" || g.type === "countersink";
  const neck = Math.abs(R - Rs) < 1e-6 ? 0 : (conical && R > Rs ? 0.6 : Math.min(Math.abs(R - Rs) * 0.8, 4));
  const total = Math.max(g.length, Math.max(top, g.type === "threadmill" && g.threadSingle ? g.fluteLen : 0) + neck + Math.max(4, Rs * 2));
  const all = pts.slice();
  // Einzahn-Gewindefräser: Hals mit kleinerem Ø bis zur Schulterlänge
  let top2 = top;
  if (g.type === "threadmill" && g.threadSingle && g.fluteLen > top) { all.push([all[all.length - 1][0], g.fluteLen]); top2 = g.fluteLen; }
  const lastX = all[all.length - 1][0];
  if (Math.abs(lastX - Rs) > 1e-6) all.push([Rs, top2 + neck]);
  all.push([Rs, total]);
  return { cut: pts, all, top, total };
}

function mirror(half: P[]): P[] {
  const right = half.filter((p, i) => !(i === 0 && p[0] === 0));
  const left = right.slice().reverse().map(([x, y]) => [-x, y] as P);
  const start: P[] = half[0][0] === 0 ? [half[0]] : [];
  return [...start, ...right, ...left];
}

const hexRgb = (hex?: string): [number, number, number] | undefined => {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex || "");
  return m ? [parseInt(m[1], 16) / 255, parseInt(m[2], 16) / 255, parseInt(m[3], 16) / 255] : undefined;
};
/** Was das Bild zeigt: Schneiden bis oben an die Nuten, dann der Rest bis zum Schaftende, auf Wunsch der Farbring */
function photoSpec(g: ToolGeom, ring?: string): PictureSpec {
  const { cut, all, top } = fullProfile(g);
  const last = cut[cut.length - 1];
  const cutter: P[] = Math.abs(last[1] - top) > 1e-9 ? [...cut, [last[0], top]] : cut;
  return { g, cut: cutter, rest: [cutter[cutter.length - 1], ...all.slice(cut.length)], ring: hexRgb(ring) };
}

export interface SideOpts { w: number; h: number; dims?: boolean; accent?: string; t?: (k: string) => string }

/** Seitenansicht. Spitze unten, Schaft oben. */
export function toolSideSvg(g: ToolGeom, o: SideOpts): string {
  const id = "tg" + (++uid);
  const { cut, all, top, total } = fullProfile(g);
  const maxR = Math.max(g.diameter, g.shankDia) / 2;
  const padX = o.dims ? 64 : 4, padTop = o.dims ? 14 : 3, padBot = o.dims ? 34 : 3;
  const s = Math.min((o.w - 2 * padX) / (2 * maxR), (o.h - padTop - padBot) / total);
  const cx = o.w / 2, by = o.h - padBot - Math.max(0, (o.h - padTop - padBot - total * s) / 2);
  const X = (x: number) => cx + x * s, Y = (y: number) => by - y * s;
  const path = (pts: P[]) => "M" + pts.map(([x, y]) => `${n(X(x))},${n(Y(y))}`).join("L") + "Z";
  const body = path(mirror(all));
  const cutPoly = path(mirror([...cut, [cut[cut.length - 1][0], top]]));
  const accent = o.accent || "#ffb547";
  const R = g.diameter / 2;

  // Spiral-/Schneiden-Linien im Schneidenbereich
  let stripes = "";
  const conical = g.type === "vbit" || g.type === "chamfer" || g.type === "countersink";
  const fl = Math.max(1, Math.min(12, Math.round(g.flutes)));
  if (g.helix === "straight" || conical || g.type === "taper") {
    for (let i = 0; i < fl; i++) {
      const a = (i + 0.5) / fl * Math.PI;
      const xr = Math.cos(a);
      if (Math.abs(xr) > 0.97) continue;
      const tx = R * xr, bx = (conical || g.type === "taper" ? g.tipDia / 2 : R) * xr;
      stripes += `<line x1="${n(X(bx))}" y1="${n(Y(0))}" x2="${n(X(tx))}" y2="${n(Y(top))}" />`;
    }
  } else {
    const k = 2 * R * Math.tan(35 * Math.PI / 180);        // Steigung über die Breite (Drallwinkel ~35°)
    const step = Math.max(top / 14, (2 * R * 1.1) / fl);
    for (let y = -k; y < top + k; y += step) {
      const comp = g.helix === "compression";
      const split = top * 0.35;
      const up = g.helix === "up" || (comp && y < split);
      const y1 = up ? y : y + k, y2 = up ? y + k : y;
      stripes += `<line x1="${n(X(-R))}" y1="${n(Y(y1))}" x2="${n(X(R))}" y2="${n(Y(y2))}" />`;
    }
  }

  // Bemaßung
  let dims = "";
  if (o.dims) {
    const tr = o.t || ((k: string) => k);
    const arrow = (x1: number, y1: number, x2: number, y2: number) =>
      `<line x1="${n(x1)}" y1="${n(y1)}" x2="${n(x2)}" y2="${n(y2)}" marker-start="url(#${id}a)" marker-end="url(#${id}a)" />`;
    // Ø unten
    const yD = by + 18;
    dims += `<line class="tg-ext" x1="${n(X(-R))}" y1="${n(Y(conical ? coneHeight(g) : 0))}" x2="${n(X(-R))}" y2="${n(yD + 4)}" />`;
    dims += `<line class="tg-ext" x1="${n(X(R))}" y1="${n(Y(conical ? coneHeight(g) : 0))}" x2="${n(X(R))}" y2="${n(yD + 4)}" />`;
    dims += arrow(X(-R), yD, X(R), yD);
    dims += `<text x="${n(cx)}" y="${n(yD + 13)}" text-anchor="middle">Ø ${fmt(g.diameter)}</text>`;
    // Schneidenlänge rechts
    const xL = X(maxR) + 14;
    dims += `<line class="tg-ext" x1="${n(X(R) + 2)}" y1="${n(Y(top))}" x2="${n(xL + 4)}" y2="${n(Y(top))}" />`;
    dims += `<line class="tg-ext" x1="${n(X(conical ? g.tipDia / 2 : R) + 2)}" y1="${n(Y(0))}" x2="${n(xL + 4)}" y2="${n(Y(0))}" />`;
    dims += arrow(xL, Y(0), xL, Y(top));
    dims += `<text x="${n(xL + 5)}" y="${n((Y(0) + Y(top)) / 2 + 4)}">${fmt(top)}</text>`;
    // Gesamtlänge links
    const xT = X(-maxR) - 16;
    dims += `<line class="tg-ext" x1="${n(X(-g.shankDia / 2) - 2)}" y1="${n(Y(total))}" x2="${n(xT - 4)}" y2="${n(Y(total))}" />`;
    dims += `<line class="tg-ext" x1="${n(X(conical ? -g.tipDia / 2 : -R) - 2)}" y1="${n(Y(0))}" x2="${n(xT - 4)}" y2="${n(Y(0))}" />`;
    dims += arrow(xT, Y(0), xT, Y(total));
    dims += `<text x="${n(xT - 5)}" y="${n((Y(0) + Y(total)) / 2 + 4)}" text-anchor="end">${fmt(total)}</text>`;
    // Schaft-Ø oben
    if (Math.abs(g.shankDia - g.diameter) > 1e-6) {
      const yS = Y(total) + 12;
      dims += `<text x="${n(X(g.shankDia / 2) + 6)}" y="${n(yS)}">${tr("tl.g.shankShort")} Ø ${fmt(g.shankDia)}</text>`;
    }
    // Winkel
    if (conical || g.type === "drill" || g.type === "spotdrill" || g.type === "taper") {
      dims += `<text x="${n(cx)}" y="${n(Y(coneHeight(g) * 0.5) + 4)}" text-anchor="middle" class="tg-angle">${fmt(g.angle)}°</text>`;
    }
    if (g.type === "threadmill") {
      // neben die Schneiden (oberhalb der Schneidenlänge), damit die Zähne sichtbar bleiben
      const lbl = g.threadSingle ? `${fmt(g.angle)}°${g.neckDia ? ` · Ø${fmt(g.neckDia)}` : ""}` : `P${fmt(g.pitch || 1)} · ${fmt(g.angle)}°`;
      dims += `<text x="${n(X(R) + 6)}" y="${n(Y(top) - 8)}" class="tg-angle">${lbl}</text>`;
    }
    if (g.type === "bullnose" && g.cornerR > 0) {
      dims += `<text x="${n(X(R) + 4)}" y="${n(Y(0) - 2)}" class="tg-angle">R${fmt(g.cornerR)}</text>`;
    }
  }

  // Bild wie ein Foto (genau der Bereich −maxR…maxR × 0…Gesamtlänge); ohne Zeichenfläche die Linien-Zeichnung
  const wI = 2 * maxR * s, hI = total * s;
  const photo = toolImageTag(photoSpec(g, o.accent), "side", { x0: -maxR, x1: maxR, y0: 0, y1: total }, wI, hI,
    `x="${n(X(-maxR))}" y="${n(Y(total))}" width="${n(wI)}" height="${n(hI)}" preserveAspectRatio="none"`);
  const drawn = photo
    ? photo
    : `<path d="${body}" fill="url(#${id}s)" stroke="#2b3036" stroke-width="0.8"/>
    <path d="${cutPoly}" fill="url(#${id}c)" stroke="#2b3036" stroke-width="0.8"/>
    <g clip-path="url(#${id}k)" stroke="rgba(30,25,15,0.7)" stroke-width="${o.dims ? 1.6 : 0.9}">${stripes}</g>`;
  return `<svg class="tool-svg" viewBox="0 0 ${o.w} ${o.h}" width="${o.w}" height="${o.h}" xmlns="http://www.w3.org/2000/svg">
    <defs>
      ${photo ? "" : `<linearGradient id="${id}s" x1="0" x2="1"><stop offset="0" stop-color="#6b737d"/><stop offset="0.45" stop-color="#d6dce3"/><stop offset="1" stop-color="#5a616a"/></linearGradient>
      <linearGradient id="${id}c" x1="0" x2="1"><stop offset="0" stop-color="#7d6a45"/><stop offset="0.45" stop-color="${accent}"/><stop offset="1" stop-color="#6e5a33"/></linearGradient>
      <clipPath id="${id}k"><path d="${cutPoly}"/></clipPath>`}
      <marker id="${id}a" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse"><path d="M0,1 L9,5 L0,9 z" fill="currentColor"/></marker>
    </defs>
    ${drawn}
    ${o.dims ? `<g class="tg-dims">${dims}</g>` : ""}
  </svg>`;
}

/** Ansicht von unten: Kreis mit N Schneiden */
export function toolEndSvg(g: ToolGeom, size: number, accent = "#ffb547"): string {
  const c = size / 2, R = size / 2 - 4;
  // Bild wie ein Foto: Blick von unten auf die Spitze, der größte Ø füllt den Kreis
  const rm = Math.max(g.diameter, 0.1) / 2;
  const photo = toolImageTag(photoSpec(g), "end", { x0: -rm, x1: rm, y0: -rm, y1: rm }, 2 * R, 2 * R, `x="${n(c - R)}" y="${n(c - R)}" width="${n(2 * R)}" height="${n(2 * R)}"`);
  if (photo) return `<svg class="tool-svg tool-end" viewBox="0 0 ${size} ${size}" width="${size}" height="${size}" xmlns="http://www.w3.org/2000/svg">${photo}</svg>`;
  const fl = Math.max(1, Math.min(12, Math.round(g.flutes)));
  let parts = "";
  for (let i = 0; i < fl; i++) {
    const a0 = i / fl * Math.PI * 2 - Math.PI / 2;
    const span = Math.min(0.55, 0.42 * (Math.PI * 2 / fl));
    const r0 = R * 0.22;
    // Spanraum (dunkle Nut) hinter der Schneide
    const p1 = [c + r0 * Math.cos(a0), c + r0 * Math.sin(a0)];
    const p2 = [c + R * Math.cos(a0), c + R * Math.sin(a0)];
    const p3 = [c + R * Math.cos(a0 - span), c + R * Math.sin(a0 - span)];
    parts += `<path d="M${n(p1[0])},${n(p1[1])} L${n(p2[0])},${n(p2[1])} A${n(R)},${n(R)} 0 0 0 ${n(p3[0])},${n(p3[1])} Q${n(c + R * 0.45 * Math.cos(a0 - span * 0.6))},${n(c + R * 0.45 * Math.sin(a0 - span * 0.6))} ${n(p1[0])},${n(p1[1])}Z" fill="#1d2126"/>`;
    // Schneide
    parts += `<line x1="${n(p1[0])}" y1="${n(p1[1])}" x2="${n(p2[0])}" y2="${n(p2[1])}" stroke="${accent}" stroke-width="2.2" stroke-linecap="round"/>`;
  }
  return `<svg class="tool-svg tool-end" viewBox="0 0 ${size} ${size}" width="${size}" height="${size}" xmlns="http://www.w3.org/2000/svg">
    <circle cx="${c}" cy="${c}" r="${R}" fill="#9aa3ad" stroke="#2b3036" stroke-width="1"/>
    ${parts}
    <circle cx="${c}" cy="${c}" r="${n(R * 0.12)}" fill="#5a616a"/>
  </svg>`;
}

/** Kleines Bild (ohne Maße) – Proportionen wie ein typisches Werkzeug dieser Art */
export function toolIconSvg(g: ToolGeom, w = 22, h = 40, accent?: string): string {
  return toolSideSvg(g, { w, h, accent });
}
