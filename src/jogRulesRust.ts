/**
 * GAMEPAD UND GEDRÜCKT HALTEN: RUST PLANT DIE FAHRT (src-tauri/src/jogrules.rs, im Fenster als WebAssembly)
 *
 * jogNow() lässt Rust sofort rechnen. Jede Antwort wird geprüft, bevor sie zur Maschine geht (velOk, capOk, stepOk
 * unten): nie schneller als erlaubt, nie weiter als gewünscht, nie über Bett oder Verfahrweg hinaus, die Zeile passt
 * zum Schritt. Besteht sie das nicht – oder fehlt das WebAssembly –, plant das Fenster wie bisher (gamepadLogic.ts,
 * holdJogLogic.ts). Die Verfahrweg-Grenzen rechnen beide (jogSure); Rusts Antwort gilt nur, wenn sie gleich ist.
 * Loslassen, Jog-Abbruch (0x85) und Stopp hängen an nichts davon. Rust schickt nichts an die Maschine.
 */
import { callNow, sameJson } from "./ruleCheckRust.ts";
import { ACTIONS, BUTTON_COUNT, SPEED_LEVELS, STEP_S } from "./gamepadLogic.ts";
import { FEED_MAX, FEED_MIN, LEVELS, Z_FALLBACK_MAX } from "./holdJogLogic.ts";

/** Rust plant sofort; nur eine Antwort, die ok() besteht, gilt – sonst rechnet das Fenster (ts) */
export function jogNow<T>(call: unknown[], ts: () => T, ok: (r: any) => boolean): T {
  const x = callNow("jog_rules_check", call);
  return x !== undefined && ok(x) ? x as T : ts();
}

/** Beide rechnen; nur wenn Rust genau dasselbe sagt, gilt seine Antwort, sonst die des Fensters (für Grenzen) */
export function jogSure<T>(call: unknown[], ts: () => T): T {
  const w = ts(), x = callNow("jog_rules_check", call);
  return x !== undefined && sameJson(x, w) ? x as T : w;
}

const EPS = 1e-6;
const num = (x: unknown): x is number => typeof x === "number" && Number.isFinite(x);
export const vec3 = (r: unknown): r is number[] => Array.isArray(r) && r.length === 3 && r.every(num);
const sameSign = (a: number, b: number) => a === 0 || Math.sign(a) === Math.sign(b);

/** Gamepad-Tempo: Richtung wie der Stick, schräg nicht schneller als maxFeed, Z nicht schneller als maxFeedZ */
export function velOk(r: unknown, stick: number[], cfg: { maxFeed: number; maxFeedZ: number }): boolean {
  if (!vec3(r)) return false;
  const f = Math.max(...SPEED_LEVELS);
  return r.every((s, i) => sameSign(s, stick[i] || 0)) && Math.hypot(r[0], r[1]) <= cfg.maxFeed * f + EPS && Math.abs(r[2]) <= cfg.maxFeedZ * f + EPS;
}

/** Nach dem Begrenzen: gleiche Richtung, nicht schneller als vorher und nicht schneller als $110–$112 */
export function capOk(r: unknown, v: number[], caps: (number | undefined)[]): boolean {
  if (!vec3(r)) return false;
  return r.every((s, i) => sameSign(s, v[i]) && Math.abs(s) <= Math.abs(v[i]) + EPS && !(caps[i] && caps[i]! > 0 && Math.abs(s) > caps[i]! + EPS));
}

/** Gedrückt halten: Richtung wie der Knopf, nicht schneller als feed und $110–$112 (Z ohne $112: Z_FALLBACK_MAX) */
export function holdVelOk(r: unknown, dir: number[], feed: number, caps: (number | undefined)[]): boolean {
  if (!vec3(r)) return false;
  const c = [caps[0], caps[1], caps[2] ?? Z_FALLBACK_MAX];
  return Math.hypot(r[0], r[1], r[2]) <= Math.max(0, feed) + EPS && r.every((s, i) => sameSign(s, dir[i] || 0) && !(c[i] && c[i]! > 0 && Math.abs(s) > c[i]! + EPS));
}

const JOG_LINE = /^\$J=G21 G91( [XYZ]-?\d+\.\d{3})+ F\d+$/;

/**
 * Ein geplanter Schritt darf zur Maschine: Zeile wie im Fenster gebaut und passend zu delta, je Achse nicht weiter als
 * v·dt und in dieselbe Richtung, das Ziel innerhalb von Bett (X/Y) und Verfahrweg (box) – stand es schon draußen,
 * dann nur zurück –, F nicht schneller als der Weg in dt.
 */
export function stepOk(s: any, v: number[], from: number[], bed: { w: number; h: number }, box: ([number, number] | null)[] = [], dt = STEP_S): boolean {
  if (!s || typeof s !== "object" || typeof s.line !== "string" || !vec3(s.delta) || !vec3(s.end) || !num(s.feed)) return false;
  const d: number[] = s.delta, end: number[] = s.end;
  for (let i = 0; i < 3; i++) {
    const want = +(v[i] / 60 * dt).toFixed(3);
    if (!sameSign(d[i], want) || Math.abs(d[i]) > Math.abs(want) + EPS) return false;
    if (Math.abs(end[i] - (from[i] + d[i])) > 1e-3) return false;
    const lims: [number, number][] = [];
    const max = i === 0 ? bed.w : i === 1 ? bed.h : 0;
    if (max > 0) lims.push([0, max]);
    const b = box[i];
    if (b) lims.push(b);
    for (const [lo, hi] of lims) {
      // 0,001 mm Spiel: das Fenster rundet den gekürzten Schritt auf 3 Stellen
      if (d[i] > 0 && from[i] + d[i] > Math.max(from[i], hi) + 1e-3) return false;
      if (d[i] < 0 && from[i] + d[i] < Math.min(from[i], lo) - 1e-3) return false;
    }
  }
  const axes = d.map((x, i) => (x ? `${"XYZ"[i]}${x.toFixed(3)}` : "")).filter(Boolean);
  if (!axes.length) return s.line === "";
  if (!JOG_LINE.test(s.line) || s.line !== `$J=G21 G91 ${axes.join(" ")} F${s.feed}`) return false;
  return s.feed >= 1 && s.feed <= Math.max(1, Math.round(Math.hypot(d[0], d[1], d[2]) / dt * 60));
}

/** Gamepad-Schritt: dazu die Achsen, an denen gekürzt wurde (0 = X, 1 = Y) */
export const padStepOk = (s: any, v: number[], from: number[], bed: { w: number; h: number }) =>
  stepOk(s, v, from, bed) && Array.isArray(s.clamped) && s.clamped.every((i: unknown) => i === 0 || i === 1);

/** Gedrückt-halten-Schritt: dazu die Ränder für die Meldung */
export const holdStepOk = (s: any, v: number[], from: number[], bed: { w: number; h: number }, box: ([number, number] | null)[]) =>
  stepOk(s, v, from, bed, box) && Array.isArray(s.edges) &&
  s.edges.every((e: any) => e && (e.axis === 0 || e.axis === 1 || e.axis === 2) && (e.why === "bed" || e.why === "travel") && typeof e.reached === "boolean");

const inRange = (x: unknown, lo: number, hi: number) => num(x) && x >= lo && x <= hi;
const btnNr = (x: unknown, min: number) => Number.isInteger(x) && (x as number) >= min && (x as number) < BUTTON_COUNT;

/** Gamepad-Einstellungen: alle Werte in ihren Grenzen, Totmann-Knopf belegt, kein Knopf doppelt oder gleich dem Totmann */
export function cfgOk(r: any): boolean {
  if (!r || typeof r !== "object" || typeof r.enabled !== "boolean" || !btnNr(r.deadman, 0)) return false;
  if (!inRange(r.deadzone, 0.05, 0.5) || !inRange(r.maxFeed, 10, 50000) || !inRange(r.maxFeedZ, 10, 50000)) return false;
  if (!r.buttons || typeof r.buttons !== "object" || Object.keys(r.buttons).length !== ACTIONS.length) return false;
  const used = new Set<number>();
  for (const a of ACTIONS) {
    const b = r.buttons[a];
    if (!btnNr(b, -1)) return false;
    if (b >= 0 && (b === r.deadman || used.has(b))) return false;
    if (b >= 0) used.add(b);
  }
  return true;
}

/** Jog-Einstellungen: Stufe bekannt, Vorschübe ganze Zahlen in FEED_MIN … FEED_MAX */
export function prefsOk(r: any): boolean {
  if (!r || typeof r !== "object" || typeof r.hold !== "boolean" || !(LEVELS as readonly string[]).includes(r.level)) return false;
  const f = r.feeds;
  return !!f && typeof f === "object" && Object.keys(f).length === LEVELS.length &&
    LEVELS.every(l => Number.isInteger(f[l]) && f[l] >= FEED_MIN && f[l] <= FEED_MAX);
}

/** Vorausschau in Millisekunden: lookahead() liegt immer zwischen 0,2 und 1 Sekunde */
export const aheadOk = (r: unknown) => inRange(r, 200, 1000);
