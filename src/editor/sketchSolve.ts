/**
 * BEDINGUNGEN WIE IN EINER PARAMETRISCHEN SKIZZE – gerechnet nur in Rust (src-tauri/src/sketchsolve.rs, sofort als
 * WebAssembly). Werkzeug: constrainTool.ts
 *
 * Bedingungen hängen an Strecken (zwei Punkte einer Polylinie) bzw. an Punkten:
 *   h / v     Strecke waagerecht / senkrecht
 *   par/perp  zwei Strecken parallel / rechtwinklig
 *   eq        zwei Strecken gleich lang
 *   len       Strecke genau so lang (Wert in Zeichen-Einheiten)
 *   coin      zwei Punkte liegen aufeinander (auch Punkte verschiedener Formen)
 *   fix       Punkt bleibt an seiner Stelle (at)
 *   onLine    Punkt liegt auf der (verlängerten) Strecke
 *   ang       Winkel von Strecke a nach b (Grad, gegen den Uhrzeigersinn; 180° weiter gilt auch)
 * Kreise: in der Punktliste stehen [Mitte, {x: Radius, y: 0}] – Punkt 0 ist also die Mitte (geht auch bei coin/fix …)
 * Bögen (CirRef mit arc): [Start, Ende, Punkt auf dem Bogen] – Mitte und Radius ergeben sich aus den drei Punkten
 *   rad       Radius genau v
 *   conc      gleiche Mitte
 *   tanL      Strecke berührt den Kreis (Abstand Mitte–Gerade = Radius)
 *   tanC      zwei Kreise berühren sich, außen oder innen (inner)
 *   onCirc    Punkt liegt auf dem Kreis
 *   eqR       gleicher Radius
 *
 * Lösen: Newton-Verfahren mit kleinstem Schritt – es wird so wenig wie möglich verschoben, und Punkte mit höherem
 * Gewicht (z. B. die zuerst angeklickte Strecke) bewegen sich weniger. Widersprechen sich Bedingungen, gibt es kein
 * Ergebnis (ok = false) und nichts wird geändert.
 */
import { rustNow } from "../wasm/rustNow.ts";

export interface P { x: number; y: number }
/** Strecke: Punkte i und j der Form id */
export interface SegRef { id: string; i: number; j: number }
export interface PtRef { id: string; i: number }
/** Kreis: id einer Kreis-Form (Punktliste [Mitte, {x: r, y: 0}]) oder eines Bogens (arc: [Start, Ende, Mitte des Bogens]) */
export interface CirRef { id: string; arc?: boolean }

let warned = false;
/** Umkreis durch drei Punkte (null = auf einer Geraden) – rechnet nur Rust (sketchsolve.rs; keine endliche Zahl hin und
 *  zurück als Text). Ohne Antwort null: dann gibt es hier keinen Kreis */
export function circumcircle(a: P, b: P, c: P): { c: P; r: number } | null {
  const plain = (v: unknown) => (typeof v === "number" && !Number.isFinite(v) ? String(v) : v);
  const p = (q: P) => ({ x: plain(q.x), y: plain(q.y) });
  type N = number | string;
  let r: { k: { c: { x: N; y: N }; r: N } | null } | null = null;
  try { r = rustNow("sketch_circumcircle", { a: p(a), b: p(b), c: p(c) }); } catch { r = null; }
  if (r && typeof r === "object" && "k" in r) return r.k ? { c: { x: Number(r.k.c.x), y: Number(r.k.c.y) }, r: Number(r.k.r) } : null;
  if (!warned) { warned = true; console.warn("circumcircle: no usable answer from Rust (WebAssembly)"); }
  return null;
}
export type GCon =
  | { k: "h" | "v"; a: SegRef }
  | { k: "par" | "perp" | "eq"; a: SegRef; b: SegRef }
  | { k: "len"; a: SegRef; v: number }
  | { k: "ang"; a: SegRef; b: SegRef; v: number }
  | { k: "coin"; p: PtRef; q: PtRef }
  | { k: "fix"; p: PtRef; at: P }
  | { k: "onLine"; p: PtRef; a: SegRef }
  | { k: "rad"; c: CirRef; v: number }
  | { k: "conc" | "eqR"; c: CirRef; d: CirRef }
  | { k: "tanL"; a: SegRef; c: CirRef }
  | { k: "tanC"; c: CirRef; d: CirRef; inner: boolean }
  | { k: "onCirc"; p: PtRef; c: CirRef };

export type Shapes = Map<string, P[]>;

/** Alle Punkte, die eine Bedingung braucht */
export function refsOf(c: GCon): PtRef[] {
  const seg = (s: SegRef): PtRef[] => [{ id: s.id, i: s.i }, { id: s.id, i: s.j }];
  const cir = (r: CirRef): PtRef[] => r.arc ? [{ id: r.id, i: 0 }, { id: r.id, i: 1 }, { id: r.id, i: 2 }] : [{ id: r.id, i: 0 }, { id: r.id, i: 1 }];
  switch (c.k) {
    case "h": case "v": case "len": return seg(c.a);
    case "par": case "perp": case "eq": case "ang": return [...seg(c.a), ...seg(c.b)];
    case "coin": return [c.p, c.q];
    case "fix": return [c.p];
    case "onLine": return [c.p, ...seg(c.a)];
    case "rad": return cir(c.c);
    case "conc": case "eqR": case "tanC": return [...cir(c.c), ...cir(c.d)];
    case "tanL": return [...seg(c.a), ...cir(c.c)];
    case "onCirc": return [c.p, ...cir(c.c)];
  }
}

/** Ids aller beteiligten Formen */
export function idsOf(c: GCon): string[] { return [...new Set(refsOf(c).map(r => r.id))]; }

function sketchNow<T>(cmd: string, args: Record<string, unknown>): T {
  const r = rustNow<T>(cmd, args);
  if (r === null) throw new Error(`${cmd}: Rust (WebAssembly) is not available`);
  return r;
}

/** Gilt die Bedingung? (tol für Längen in Zeichen-Einheiten, Winkel ~ tol/100) – rechnet Rust */
export const satisfied = (c: GCon, shapes: Shapes, tol = 1e-3): boolean => sketchNow("sketch_satisfied", { c, shapes: [...shapes], tol });

export interface SolveResult { ok: boolean; shapes: Shapes; iterations: number }

/**
 * Bedingungen erfüllen, mit möglichst kleinen Verschiebungen. weight(id, i): wie schwer ein Punkt zu bewegen ist (Standard 1).
 * Das Ergebnis enthält neue Punktlisten (die Eingabe bleibt unverändert). Rechnet nur Rust (sketchsolve.rs, WebAssembly).
 */
export function solve(shapes: Shapes, cons: GCon[], weight: (id: string, i: number) => number = () => 1, maxIter = 60): SolveResult {
  const weights = Object.fromEntries([...shapes].map(([id, pts]) => [id, pts.map((_, i) => weight(id, i))]));
  const r = sketchNow<{ ok: boolean; shapes: [string, P[]][]; iterations: number }>("sketch_solve", { shapes: [...shapes], cons, weights, maxIter });
  return { ok: r.ok, shapes: new Map(r.shapes), iterations: r.iterations };
}

/** Wie viele Freiheiten bleiben (0 = voll bestimmt) – rechnet nur Rust */
export const freedom = (shapes: Shapes, cons: GCon[], circles: Set<string> = new Set()): number =>
  sketchNow("sketch_freedom", { shapes: [...shapes], cons, circles: [...circles] });
