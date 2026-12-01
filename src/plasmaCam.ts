/**
 * PLASMA-G-CODE – der G-Code selbst entsteht nur in Rust (plasmagcode.rs, Auftrag aus plasmaJob.ts). Hier bleiben die
 * Planung je Form (planShape: Spalt, Richtung, Startecke, Anfahrbahn – Rust prüft sie, cutplan.rs), das Zeichnen der
 * Anfahrbahnen und generatePlasmaGcode als Aufruf von Rust. So entsteht das Programm:
 *
 * Pro Kontur:
 *   1. Schnittspalt-Ausgleich: außen um Spalt/2 nach außen, innen (Löcher) nach innen,
 *      "auf Linie" und offene Linien ohne Versatz (wie die Bahn-Korrektur beim Fräsen)
 *   2. Richtung: Teile im Uhrzeigersinn, Löcher gegen den Uhrzeigersinn
 *      (bei üblichem Gasdrall liegt die saubere Schnittkante dann am Teil)
 *   3. Startpunkt an einer Ecke (dort sieht man den Ansatz am wenigsten)
 *   4. Anfahrbahn (Lead-in) vom Abfall her: außen von außen, bei Löchern aus dem Loch
 *   5. Einstechen: auf Einstechhöhe, Brenner an (M3), warten, auf Schneidhöhe, schneiden
 *   6. Überlauf am Ende, auf Wunsch Ausfahrbahn in den Abfall, Brenner aus (M5), hoch auf Sicherheitshöhe
 *
 * Höhenregelung (THC):
 *   - externe Box: nach dem Einstechen (Maschine steht ohnehin) über M8/M7 freigeben,
 *     nach M5 mit M9 sperren. Mitten im Schnitt wird nicht geschaltet – M7/M8/M9 lassen
 *     GRBL kurz anhalten, das gäbe eine Delle.
 *   - grblHAL-Plasma-Plugin: M63 P2 / M62 P2 schalten bewegungs-synchron, ohne Anhalten.
 *     Damit wird die THC kurz vor Konturende gesperrt (Anti-Dive: der Brenner taucht
 *     sonst beim Abbremsen ins Blech, weil die Lichtbogenspannung steigt).
 *   - Kleine Löcher: ohne THC und langsamer (sauberere Löcher, kein Abtauchen).
 *
 * Reihenfolge: Schnitte in Listen-Reihenfolge; darin offene Linien, dann geschlossene
 * Konturen von klein nach groß (Löcher vor dem Teil – sonst fällt das Teil vorher heraus).
 * Mit "Reihenfolge optimieren": innerhalb eines Schnitts die Reihenfolge mit den kürzesten
 * Leerfahrten, Löcher weiter vor ihrem Teil, Einstichpunkte unverändert (siehe cutOrder.ts).
 */
import { MM_TO_PIXEL, shapeToPaths, Pt } from "./shapeTransform";
import { offsetPolygon, polygonArea, pointInPoly } from "./polyOffset";
import { cutForShape, plasmaSettings, PlasmaCut } from "./plasmaCuts";
import { t } from "./i18n/i18n";
import { tabRuns } from "./tabs";
import { applyCut, cutDirOf, cutStartMm, cutStartOf, orientClosed, rotateLoopTo } from "./cutSetting";
import { boxOf, resolveOp } from "./plasmaSpot";
import { finishPlanRecord, notePlasmaPlan, plain, planRecording, shapeCutData, startPlanRecord } from "./planRust";
import { rustNow, sureNow } from "./wasm/rustNow";
import { plasmaJob } from "./plasmaJob";

export const AVOID_MARGIN = 5; // mm Abstand der Leerfahrt-Umwege zu ausgeschnittenen Teilen

export interface PlasmaPlan {
  pts: Pt[];          // Kontur in Schneid-Richtung, beginnt am Startpunkt (mm)
  closed: boolean;
  lead: Pt | null;    // Einstichpunkt der Anfahrbahn (mm) – null = direkt auf der Kontur
  over: Pt[];         // Überlauf-Punkte nach dem Schließen
  out: Pt | null;     // Ende der Ausfahrbahn im Abfall (mm) – null = keine
  area: number;
  hole: boolean;      // Innenkontur (Loch)
  size: number;       // größte Ausdehnung der Kontur in mm
  runs: Pt[][] | null; // mit Haltestegen: Schneid-Stücke (dazwischen Brenner aus, neu einstechen)
}

interface ShapePlan { plans: PlasmaPlan[]; tooSmall: boolean; leadShort: boolean; dirByHand?: boolean; startInTab?: boolean }

/**
 * Was mit einer Form geschieht (plasmaSpot.ts): schneiden, nur die Mitte ankörnen (dann der Punkt in mm) oder auslassen.
 */
export function shapeOp(shape: any): { op: "cut" | "skip" } | { op: "spot"; at: Pt } {
  const paths = shapeToPaths(shape).filter(p => p.pts.length >= 2);
  const op = resolveOp(shape, paths, plasmaSettings.spotMax * MM_TO_PIXEL);
  if (op !== "spot") return { op };
  const c = boxOf(paths)!.centre;
  return { op: "spot", at: { x: c.x / MM_TO_PIXEL, y: c.y / MM_TO_PIXEL } };
}

// ---------------------------------------------------------------------
// Planung (mit Zwischenspeicher – wird auch fürs Zeichnen benutzt)
// ---------------------------------------------------------------------

const cache = new WeakMap<object, { sig: string; plan: ShapePlan; input: unknown }>();

function sigOf(shape: any, cut: PlasmaCut): string {
  let a = 0, b = 0;
  const pts = shape.points || [];
  for (let i = 0; i < pts.length; i++) { a += pts[i].x * (i % 7 + 1); b += pts[i].y * (i % 5 + 1); }
  return [shape.type, shape.millingMode, shape.x, shape.y, shape.w, shape.h, shape.midX, shape.midY, pts.length,
    a.toFixed(3), b.toFixed(3), cut.kerf, cut.leadIn, cut.leadOut, plasmaSettings.overcut, cut.leadOut > 0 ? plasmaSettings.smallHole : 0,
    shape.tabMode, shape.tabN, shape.tabLen, JSON.stringify(shape.tabPts || []), shape.cutStart, shape.cutDir].join("|");
}

export function planShape(shape: any, cut: PlasmaCut): ShapePlan {
  const sig = sigOf(shape, cut);
  let c = cache.get(shape);
  if (!c || c.sig !== sig) {
    const { plan, input } = computePlan(shape, cut);
    // Rust (cutplan.rs, im Fenster als WebAssembly) plant dieselbe Form; sein Plan gilt nur, wenn er genau dem des
    // Fensters gleicht – so bleibt der G-Code derselbe. Ohne WebAssembly gilt der Plan des Fensters
    const used = sureNow<ShapePlan>("plan_check", { job: { plasma: [input], laser: [] } }, () => plan, "plasmaPlan", r => r.plasma[0]);
    c = { sig, plan: used, input };
    cache.set(shape, c);
  }
  // beim Erzeugen des G-Codes: für den Vergleich mit Rust merken (planRust.ts)
  if (planRecording()) notePlasmaPlan(c.input, c.plan);
  return c.plan;
}

function computePlan(shape: any, cut: PlasmaCut): { plan: ShapePlan; input: unknown } {
  const res: ShapePlan = { plans: [], tooSmall: false, leadShort: false };
  const mode = shape.millingMode || "outside";
  // womit geplant wird – Rust (cutplan.rs) rechnet daraus dasselbe nach
  const paths: { closed: boolean; pts: Pt[]; loops: Pt[][] | null }[] = [];
  const input = { cut: shapeCutData(shape), mode, kerf: cut.kerf, leadIn: cut.leadIn, leadOut: cut.leadOut, overcut: plasmaSettings.overcut, smallHole: plasmaSettings.smallHole, paths };
  for (const path of shapeToPaths(shape)) {
    if (path.pts.length < 2) continue;
    const pts = path.pts.map(p => ({ x: p.x / MM_TO_PIXEL, y: p.y / MM_TO_PIXEL }));

    if (!path.closed || mode === "on-line") {
      paths.push({ closed: path.closed, pts: plain(pts), loops: null });
      res.plans.push({ pts: applyCut(pts, path.closed, shape), closed: path.closed, lead: null, over: [], out: null, area: 0, hole: false, size: extent(pts), runs: null });
      continue;
    }
    const outside = mode === "outside";
    let loops: Pt[][] = [pts];
    if (cut.kerf > 0) {
      try { loops = offsetPolygon(pts, (outside ? 1 : -1) * (cut.kerf / 2), 0.02); } catch { loops = []; }
    }
    paths.push({ closed: true, pts: plain(pts), loops: loops.map(plain) });
    if (!loops.length) { res.tooSmall = true; continue; }

    for (let loop of loops) {
      loop = cleanLoop(loop, 0.05);
      if (loop.length < 3) continue;
      // Richtung: außen im Uhrzeigersinn, Löcher gegen den Uhrzeigersinn
      // Von Hand gesetzte Richtung gewinnt (cutSetting.ts), dann liegt die saubere Schnittkante aber auf der anderen Seite
      const ccw = polygonArea(loop) > 0;
      const dirHand = cutDirOf(shape);
      if (dirHand === "cw" || dirHand === "ccw") {
        if ((dirHand === "ccw") === outside) res.dirByHand = true;
        loop = orientClosed(loop, dirHand);
      } else if (outside === ccw) loop = loop.slice().reverse();
      // Startpunkt von Hand, sonst an der schärfsten Ecke
      const startHand = cutStartMm(shape);
      if (startHand) loop = rotateLoopTo(loop, startHand);
      else {
        const si = cornerIndex(loop);
        loop = loop.slice(si).concat(loop.slice(0, si));
      }
      let lead = leadPoint(loop, outside, cut.leadIn);
      if (cut.leadIn > 0 && !lead) res.leadShort = true;
      // Haltestege: Lücke auf der Bahn = Steglänge + Schnittspalt; kein Überlauf (der liefe in einen Steg)
      const tr = tabRuns(shape, loop, q => ({ x: q.x / MM_TO_PIXEL, y: q.y / MM_TO_PIXEL }), (Number(shape.tabLen) || 0) + cut.kerf);
      if (tr?.rotated) lead = null;
      if (tr?.rotated && cutStartOf(shape) !== null) res.startInTab = true;
      const over = tr ? [] : overcutPoints(loop, plasmaSettings.overcut);
      const plan: PlasmaPlan = { pts: loop, closed: true, lead, over, out: null, area: Math.abs(polygonArea(loop)), hole: !outside, size: extent(loop), runs: tr ? tr.runs : null };
      // Ausfahrbahn vom Ende (nach dem Überlauf) in den Abfall. Nicht mit Haltestegen (endet am Steg) und nicht bei
      // kleinen Löchern: dort macht sie aus dem Loch eine Kerbe
      if (cut.leadOut > 0 && !tr && !isSmallHole(plan)) plan.out = leadPoint(loopFrom(loop, over), outside, cut.leadOut);
      res.plans.push(plan);
    }
  }
  return { plan: res, input };
}

const lastOf = (pts: Pt[]) => pts[pts.length - 1];

/** Kontur ab dem Ende des Überlaufs: erster Punkt = dort, wo der Brenner steht */
function loopFrom(loop: Pt[], over: Pt[]): Pt[] {
  if (!over.length) return loop;
  const end = lastOf(over), k = over.length; // der Überlauf hat k Punkte: k − 1 ganze Strecken und ein Stück der nächsten
  const rest = loop.slice(k % loop.length).concat(loop.slice(0, k % loop.length));
  return Math.hypot(rest[0].x - end.x, rest[0].y - end.y) < 1e-6 ? rest : [end, ...rest];
}

/** größte Ausdehnung (Breite oder Höhe) */
function extent(pts: Pt[]): number {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const p of pts) { x0 = Math.min(x0, p.x); y0 = Math.min(y0, p.y); x1 = Math.max(x1, p.x); y1 = Math.max(y1, p.y); }
  return pts.length ? Math.max(x1 - x0, y1 - y0) : 0;
}

/** Ist das ein "kleines Loch" (ohne THC, langsamer)? */
export function isSmallHole(p: PlasmaPlan): boolean {
  return p.closed && p.hole && plasmaSettings.smallHole > 0 && p.size <= plasmaSettings.smallHole + 1e-9;
}

/**
 * Kontur aufräumen: Punkte näher als tol zusammenfassen und "Zacken" entfernen
 * (Hin-und-zurück-Stücke, wie sie beim Versetzen entstehen können).
 */
function cleanLoop(loop: Pt[], tol: number): Pt[] {
  let pts: Pt[] = [];
  for (const p of loop) {
    const last = pts[pts.length - 1];
    if (!last || Math.hypot(p.x - last.x, p.y - last.y) > tol) pts.push(p);
  }
  while (pts.length > 3 && Math.hypot(pts[0].x - pts[pts.length - 1].x, pts[0].y - pts[pts.length - 1].y) <= tol) pts.pop();
  let changed = true;
  while (changed && pts.length > 3) {
    changed = false;
    for (let i = 0; i < pts.length && pts.length > 3; i++) {
      const n = pts.length;
      const a = pts[(i - 1 + n) % n], p = pts[i], b = pts[(i + 1) % n];
      const ux = p.x - a.x, uy = p.y - a.y, vx = b.x - p.x, vy = b.y - p.y;
      const lu = Math.hypot(ux, uy), lv = Math.hypot(vx, vy);
      // fast genau umkehren = Zacke
      if (lu > 0 && lv > 0 && (ux * vx + uy * vy) / (lu * lv) < -0.95) { pts.splice(i, 1); changed = true; i--; }
    }
  }
  return pts;
}

/** Punkt, der auf der Kontur mindestens dist vom Index i entfernt liegt (vor- oder rückwärts) */
function farPoint(loop: Pt[], i: number, step: 1 | -1, dist: number): Pt {
  const n = loop.length, p = loop[i];
  for (let k = 1; k < n; k++) {
    const q = loop[((i + step * k) % n + n) % n];
    if (Math.hypot(q.x - p.x, q.y - p.y) >= dist) return q;
  }
  return loop[((i + step) % n + n) % n];
}

/** Ecken, deren Knick sich um weniger unterscheidet (rad, ~0,0000001°), zählen als gleich scharf: dann bleibt die
 *  frühere. Sonst entschiede die letzte Stelle der Rechnung (z. B. bei regelmäßigen Vielecken) – und die kann in
 *  Rust oder auf einem anderen Rechner anders gerundet sein. Andreas, 28.11.2026: „Yes, first corner“ */
export const CORNER_TIE = 1e-9;

/** Index der schärfsten Ecke (Richtungsänderung > 30°), sonst 0; bei gleich scharfen Ecken die erste */
export function cornerIndex(loop: Pt[]): number {
  let best = 0, bestTurn = 0.52; // ~30°
  const n = loop.length;
  for (let i = 0; i < n; i++) {
    // Richtung über mindestens 0,5 mm messen – winzige Stücke täuschen sonst Ecken vor
    const a = farPoint(loop, i, -1, 0.5), p = loop[i], b = farPoint(loop, i, 1, 0.5);
    const ux = p.x - a.x, uy = p.y - a.y, vx = b.x - p.x, vy = b.y - p.y;
    const lu = Math.hypot(ux, uy), lv = Math.hypot(vx, vy);
    if (lu < 1e-6 || lv < 1e-6) continue;
    const turn = Math.acos(Math.max(-1, Math.min(1, (ux * vx + uy * vy) / (lu * lv))));
    if (turn > bestTurn + CORNER_TIE) { bestTurn = turn; best = i; }
  }
  return best;
}

/**
 * Einstichpunkt senkrecht zur Kontur auf der Abfallseite. Bei kleinen Löchern wird die
 * Anfahrbahn verkürzt; passt gar nichts, wird direkt auf der Kontur eingestochen.
 */
export function leadPoint(loop: Pt[], outside: boolean, len: number): Pt | null {
  if (!(len > 0)) return null;
  const p0 = loop[0];
  // Richtung am Start: Mittel aus ankommender und abgehender Strecke
  const prev = farPoint(loop, 0, -1, 0.5), next = farPoint(loop, 0, 1, 0.5);
  let dx = (next.x - p0.x) / (Math.hypot(next.x - p0.x, next.y - p0.y) || 1)
         + (p0.x - prev.x) / (Math.hypot(p0.x - prev.x, p0.y - prev.y) || 1);
  let dy = (next.y - p0.y) / (Math.hypot(next.x - p0.x, next.y - p0.y) || 1)
         + (p0.y - prev.y) / (Math.hypot(p0.x - prev.x, p0.y - prev.y) || 1);
  const l = Math.hypot(dx, dy);
  if (l < 1e-9) { dx = next.x - p0.x; dy = next.y - p0.y; } else { dx /= l; dy /= l; }
  for (let L = len, k = 0; k < 4; k++, L /= 2) {
    for (const s of [1, -1]) {
      const nx = -dy * s, ny = dx * s;
      const q = { x: p0.x + nx * L, y: p0.y + ny * L };
      const mid = { x: p0.x + nx * L * 0.5, y: p0.y + ny * L * 0.5 };
      const inQ = pointInPoly(q.x, q.y, loop), inM = pointInPoly(mid.x, mid.y, loop);
      // außen: Einstich außerhalb des Teils; Loch: Einstich im Loch
      if (outside ? (!inQ && !inM) : (inQ && inM)) return q;
    }
  }
  return null;
}

/** Punkte für den Überlauf: vom Startpunkt aus ein Stück die Kontur entlang */
export function overcutPoints(loop: Pt[], len: number): Pt[] {
  const out: Pt[] = [];
  let rest = len;
  for (let i = 1; i <= loop.length && rest > 1e-6; i++) {
    const a = loop[i - 1], b = loop[i % loop.length];
    const d = Math.hypot(b.x - a.x, b.y - a.y);
    if (d < 1e-9) continue;
    if (d >= rest) { out.push({ x: a.x + (b.x - a.x) * (rest / d), y: a.y + (b.y - a.y) * (rest / d) }); rest = 0; }
    else { out.push(b); rest -= d; }
  }
  return out;
}

// ---------------------------------------------------------------------
// G-Code
// ---------------------------------------------------------------------

/**
 * Plasma-G-Code der Formen – gerechnet nur in Rust (plasmagcode.rs): Auftrag aus plasmaJob.ts, sofort als WebAssembly
 * (in der App fragt cam.ts dieselbe Rechnung über die Brücke). Nur Faltlinien: kein Programm, ein Hinweis.
 * Kann Rust nicht: Fehler mit dem Grund.
 */
export function generatePlasmaGcode(shapes: any[]): { gcode: string | null; warnings: string[] } {
  const folds = shapes.filter(s => s.foldLine).length;
  if (folds === shapes.length) return { gcode: null, warnings: folds ? [t("fold.plasmaSkipped", { n: folds })] : [] };
  // die Planung je Form (planShape) für tests/cutPlanRust.test.ts festhalten (planRust.ts)
  startPlanRecord();
  let job: ReturnType<typeof plasmaJob>;
  try { job = plasmaJob(shapes); } finally { finishPlanRecord(); }
  if ("no" in job) throw new Error("plasma G-code: " + job.no);
  const r = rustNow<{ gcode: string | null; warnings: { key: string; p: [string, string][] }[] }>("plasma_generate", { job });
  if (!r || !Array.isArray(r.warnings)) throw new Error("plasma G-code: no answer from Rust (WebAssembly)");
  return { gcode: r.gcode, warnings: r.warnings.map(w => t(w.key, Object.fromEntries(w.p))) };
}

export function drawPlasmaLeads(ctx: CanvasRenderingContext2D, shapes: any[], sx: (x: number) => number, sy: (y: number) => number) {
  ctx.save();
  ctx.lineWidth = 1.5;
  const px = (v: number) => v * MM_TO_PIXEL;
  for (const s of shapes) {
    const cut = cutForShape(s);
    if (!cut) continue;
    const what = shapeOp(s);
    if (what.op === "skip") continue;
    if (what.op === "spot") {
      // Ankörn-Punkt: Kreuz mit Punkt in der Mitte
      const x = sx(px(what.at.x)), y = sy(px(what.at.y));
      ctx.strokeStyle = cut.color;
      ctx.beginPath();
      ctx.moveTo(x - 6, y); ctx.lineTo(x + 6, y); ctx.moveTo(x, y - 6); ctx.lineTo(x, y + 6);
      ctx.stroke();
      ctx.fillStyle = "#fff";
      ctx.beginPath(); ctx.arc(x, y, 2, 0, Math.PI * 2); ctx.fill();
      continue;
    }
    const sp = planShape(s, cut);
    for (const p of sp.plans) {
      const st = p.pts[0];
      const pierce = p.lead || st;
      if (p.lead) {
        ctx.strokeStyle = cut.color;
        ctx.beginPath();
        ctx.moveTo(sx(px(p.lead.x)), sy(px(p.lead.y)));
        ctx.lineTo(sx(px(st.x)), sy(px(st.y)));
        ctx.stroke();
      }
      if (p.out) {
        const e = p.over.length ? lastOf(p.over) : st;
        ctx.strokeStyle = cut.color;
        ctx.setLineDash([4, 3]);
        ctx.beginPath();
        ctx.moveTo(sx(px(e.x)), sy(px(e.y)));
        ctx.lineTo(sx(px(p.out.x)), sy(px(p.out.y)));
        ctx.stroke();
        ctx.setLineDash([]);
      }
      // Einstich: kleiner Kreis mit Kreuz
      const x = sx(px(pierce.x)), y = sy(px(pierce.y));
      ctx.strokeStyle = "#fff";
      ctx.fillStyle = cut.color;
      ctx.beginPath();
      ctx.arc(x, y, 3.2, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
      // Richtungspfeil kurz nach dem Start
      if (p.pts.length > 1) {
        const b = p.pts[1];
        const ax = sx(px(st.x)), ay = sy(px(st.y)), bx = sx(px(b.x)), by = sy(px(b.y));
        const d = Math.hypot(bx - ax, by - ay);
        if (d > 12) {
          const ux = (bx - ax) / d, uy = (by - ay) / d;
          const tx = ax + ux * Math.min(22, d * 0.5), ty = ay + uy * Math.min(22, d * 0.5);
          ctx.fillStyle = cut.color;
          ctx.beginPath();
          ctx.moveTo(tx + ux * 5, ty + uy * 5);
          ctx.lineTo(tx - ux * 3 - uy * 4, ty - uy * 3 + ux * 4);
          ctx.lineTo(tx - ux * 3 + uy * 4, ty - uy * 3 - ux * 4);
          ctx.closePath();
          ctx.fill();
        }
      }
    }
    if (sp.tooSmall) {
      ctx.save();
      ctx.strokeStyle = "#ff4d4d";
      ctx.lineWidth = 2.5;
      ctx.setLineDash([6, 4]);
      for (const path of shapeToPaths(s)) {
        if (path.pts.length < 2) continue;
        ctx.beginPath();
        ctx.moveTo(sx(path.pts[0].x), sy(path.pts[0].y));
        for (let i = 1; i < path.pts.length; i++) ctx.lineTo(sx(path.pts[i].x), sy(path.pts[i].y));
        if (path.closed) ctx.closePath();
        ctx.stroke();
      }
      ctx.restore();
    }
  }
  ctx.restore();
}
