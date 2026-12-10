/**
 * GAMEPAD, GEDRÜCKT HALTEN UND PFEIL-KNÖPFE: NUR RUST PLANT DIE FAHRT (src-tauri/src/jogrules.rs, im Fenster als WebAssembly)
 *
 * Jede Regel fragt Rust sofort. Eine Antwort gilt nur, wenn sie die Prüfung unten besteht: nie schneller als erlaubt,
 * nie weiter als gewünscht, nie über Bett oder Verfahrweg hinaus, die Zeile passt zum Schritt (velOk, capOk, stepOk …).
 * Ohne brauchbare Antwort gilt immer das Sichere: kein Schritt, keine Fahrt, gesperrt, anhalten – das Fenster rechnet
 * nicht mehr selbst. Loslassen, Jog-Abbruch (0x85) und Stopp hängen an nichts davon. Rust schickt nichts an die Maschine.
 */
import { rustNow } from "./wasm/rustNow.ts";
import { ACTIONS, BUTTON_COUNT, SPEED_LEVELS, STEP_S, type BlockReason, type GamepadAction, type GamepadCommand, type GamepadConfig, type GamepadContext } from "./gamepadLogic.ts";
import { FEED_MAX, FEED_MIN, LEVELS, Z_FALLBACK_MAX, type HoldAction, type HoldBlock, type HoldContext, type HoldStep, type JogPrefs, type TravelEnv } from "./holdJogLogic.ts";

/** NaN (unbekannt) wird null, ±Unendlich (z. B. „noch nie abgebrochen“) eine sehr große Zahl – so rechnet Rust wie vorher */
const toJson = (_k: string, v: unknown) => (typeof v === "number" && !Number.isFinite(v) ? (Number.isNaN(v) ? null : v > 0 ? 1e300 : -1e300) : v);

const warned = new Set<string>();
/** Nur Rust rechnet; nur eine Antwort, die ok() besteht, gilt – sonst `none` (das Sichere), die Konsole sagt es einmal */
export function jogRule<T>(call: unknown[], none: T, ok: (r: any) => boolean): T {
  const r = rustNow<unknown[]>("jog_rules_check", { calls: [call] }, toJson);
  const x = Array.isArray(r) && r.length === 1 ? r[0] : undefined;
  if (x !== undefined && ok(x)) return x as T;
  const name = String(call[0]);
  if (!warned.has(name)) {
    warned.add(name);
    console.warn(`jog ${name}: no usable answer from Rust (WebAssembly) – not driving`);
  }
  return none;
}

const EPS = 1e-6;
const num = (x: unknown): x is number => typeof x === "number" && Number.isFinite(x);
export const vec3 = (r: unknown): r is number[] => Array.isArray(r) && r.length === 3 && r.every(num);
const sameSign = (a: number, b: number) => a === 0 || Math.sign(a) === Math.sign(b);
const inRange = (x: unknown, lo: number, hi: number) => num(x) && x >= lo && x <= hi;
const isBool = (r: unknown) => typeof r === "boolean";
const BLOCKS = ["notConnected", "protocol", "alarm", "job", "busy", "dialog", "focus", "state"];
const blockOk = (r: unknown) => r === null || BLOCKS.includes(r as string);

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
 * Ein geplanter Schritt darf zur Maschine: Zeile passend zu delta, je Achse nicht weiter als v·dt und in dieselbe
 * Richtung, das Ziel innerhalb von Bett (X/Y) und Verfahrweg (box) – stand es schon draußen, dann nur zurück –,
 * F nicht schneller als der Weg in dt.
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
      // 0,001 mm Spiel: der gekürzte Schritt wird auf 3 Stellen gerundet
      if (d[i] > 0 && from[i] + d[i] > Math.max(from[i], hi) + 1e-3) return false;
      if (d[i] < 0 && from[i] + d[i] < Math.min(from[i], lo) - 1e-3) return false;
    }
  }
  const axes = d.map((x, i) => (x ? `${"XYZ"[i]}${x.toFixed(3)}` : "")).filter(Boolean);
  if (!axes.length) return s.line === "";
  if (!JOG_LINE.test(s.line) || s.line !== `$J=G21 G91 ${axes.join(" ")} F${s.feed}`) return false;
  return s.feed >= 1 && s.feed <= Math.max(1, Math.round(Math.hypot(d[0], d[1], d[2]) / dt * 60));
}

/** Gamepad-Schritt alter Art (planStep): dazu die Achsen, an denen gekürzt wurde (0 = X, 1 = Y) */
export const padStepOk = (s: any, v: number[], from: number[], bed: { w: number; h: number }) =>
  stepOk(s, v, from, bed) && Array.isArray(s.clamped) && s.clamped.every((i: unknown) => i === 0 || i === 1);

/** Gedrückt-halten- und Gamepad-Schritt: dazu die Ränder für die Meldung */
export const holdStepOk = (s: any, v: number[], from: number[], bed: { w: number; h: number }, box: ([number, number] | null)[]) =>
  stepOk(s, v, from, bed, box) && Array.isArray(s.edges) &&
  s.edges.every((e: any) => e && (e.axis === 0 || e.axis === 1 || e.axis === 2) && (e.why === "bed" || e.why === "travel") && typeof e.reached === "boolean");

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

/** Vorausschau in Millisekunden: liegt immer zwischen 0,2 und 1 Sekunde */
export const aheadOk = (r: unknown) => inRange(r, 200, 1000);

/** Verfahrweg je Achse: unbekannt (null) oder ein Bereich unten ≤ oben */
const boxOk = (r: unknown) => Array.isArray(r) && r.length === 3 &&
  r.every(b => b === null || (Array.isArray(b) && b.length === 2 && num(b[0]) && num(b[1]) && b[0] <= b[1]));

type Box = ([number, number] | null)[];
type Bed = { w: number; h: number };

// ---------------- Gamepad ----------------

/** Gespeicherte Einstellungen prüfen; null = Rust hat nicht geantwortet (dann bleibt das Gamepad aus) */
export const normalizeConfig = (raw: unknown): GamepadConfig | null => jogRule(["normalizeConfig", raw], null, cfgOk);
/** Knopf belegen; ohne brauchbare Antwort bleibt die Belegung, wie sie war */
export const assignButton = (cfg: GamepadConfig, target: GamepadAction | "deadman", btn: number): GamepadConfig =>
  jogRule(["assignButton", cfg, target, btn], cfg,
    r => cfgOk(r) && r.enabled === cfg.enabled && r.maxFeed === cfg.maxFeed && r.maxFeedZ === cfg.maxFeedZ);
export const stickValue = (v: number, deadzone: number): number => jogRule(["stickValue", v, deadzone], 0, r => inRange(r, -1, 1));
export const updateArmed = (armed: boolean[], values: number[], deadman: boolean): boolean[] =>
  jogRule(["updateArmed", armed, values, deadman], [false, false, false], r => Array.isArray(r) && r.length === values.length && r.every(isBool));
export const velocity = (stick: number[], cfg: { maxFeed: number; maxFeedZ: number }, level: number): number[] | null =>
  jogRule(["velocity", stick, { maxFeed: cfg.maxFeed, maxFeedZ: cfg.maxFeedZ }, level], null, r => velOk(r, stick, cfg));
export const limitToMachine = (v: number[] | null, caps: (number | undefined)[]): number[] | null =>
  v && jogRule(["limitToMachine", v, caps], null, r => capOk(r, v, caps));
/** Vorausschau in Sekunden (0,2 … 1); ohne Antwort NaN – dann geht kein Schritt hinaus */
export const lookahead = (feed: number, accel: number | undefined): number => jogRule(["lookahead", feed, accel ?? null], NaN, r => inRange(r, 0.2, 1));
export const blockReason = (c: GamepadContext): BlockReason | null => jogRule(["blockReason", c], "state", blockOk);
export const isDriving = (c: GamepadContext, deadman: boolean, stick: number[]): boolean => jogRule(["isDriving", c, deadman, stick], false, isBool);
export const canStartDrive = (state: string, now: number, cancelAt: number): boolean => jogRule(["canStartDrive", state, now, cancelAt], false, isBool);
const COMMANDS = ["start", "pause", "resume", "hold", "home", "zeroXY", "zeroZ", "speedUp", "speedDown"];
export const resolveAction = (a: GamepadAction, c: GamepadContext, deadman: boolean): GamepadCommand | null =>
  jogRule(["resolveAction", a, c, deadman], null, r => r === null || COMMANDS.includes(r));

// ---------------- Gedrückt halten und Pfeil-Knöpfe ----------------

/** Gespeicherte Einstellungen prüfen; null = Rust hat nicht geantwortet (dann gelten die Startwerte) */
export const normalizePrefs = (raw: unknown): JogPrefs | null => jogRule(["normalizePrefs", raw], null, prefsOk);
/** Schieberegler: ohne brauchbare Antwort bleibt alles, wie es war */
export const setLevelFeed = (p: JogPrefs, feed: number): JogPrefs =>
  jogRule(["setLevelFeed", p, feed], p, r => prefsOk(r) && r.level === p.level && r.hold === p.hold);
export const holdSupported = (protocol: string, firmware: string): boolean => jogRule(["holdSupported", protocol, firmware], false, isBool);
export const holdBlock = (c: HoldContext): HoldBlock | null => jogRule(["holdBlock", c], "state", blockOk);
const HOLD_ACTIONS = ["start", "drive", "wait", "stop", "idle"];
export const holdAction = (held: boolean, block: HoldBlock | null, driving: boolean, state: string, now: number, cancelAt: number): HoldAction =>
  jogRule(["holdAction", held, block, driving, state, now, cancelAt], "stop", r => HOLD_ACTIONS.includes(r));
/** Jog-Abbruch wiederholen? Ohne Antwort ja – ein weiteres 0x85 schadet nicht */
export const shouldRetryCancel = (o: { driving: boolean; connected: boolean; state: string; retries: number; now: number; lastSent: number; cancelAt: number }): boolean =>
  jogRule(["shouldRetryCancel", o], true, isBool);
export const holdVelocity = (dir: number[], feed: number, caps: (number | undefined)[]): number[] | null =>
  jogRule(["holdVelocity", dir, feed, caps], null, r => holdVelOk(r, dir, feed, caps));
/** Vorausschau in Millisekunden (200 … 1000); ohne Antwort NaN – dann geht kein Schritt hinaus */
export const aheadMs = (v: number[] | null, accels: (number | undefined)[]): number => (v ? jogRule(["aheadMs", v, accels], NaN, aheadOk) : NaN);
/** Verfahrweg; null = Rust hat nicht geantwortet – dann wird nicht gefahren (nicht: „unbekannt“, das ist [null, null, null]) */
export const travelBox = (env: TravelEnv): Box | null => jogRule(["travelBox", env], null, boxOk);
export const planHoldStep = (v: number[] | null, from: number[], bed: Bed | null, box: Box | null): HoldStep | null =>
  v && bed && box && jogRule(["planHoldStep", v, from, bed, box], null, r => holdStepOk(r, v, from, bed, box));
export const dirFromCmd = (cmd: string): number[] => jogRule(["dirFromCmd", cmd], [0, 0, 0], r => vec3(r) && r.every(x => x === 0 || x === 1 || x === -1));
/** Ein Wert gegen den Verfahrweg kürzen: nie weiter, nie in die andere Richtung; ohne Antwort 0 (nicht fahren) */
export const clampAxis = (p: number, d: number, lo: number, hi: number): number =>
  jogRule(["clampAxis", p, d, lo, hi], 0, r => num(r) && sameSign(r, d) && Math.abs(r) <= Math.abs(d) + EPS);
/** Bett-Grenze: keine (0) mit eigenem Nullpunkt oder wenn der Verfahrweg (box) ganz woanders liegt; ohne Antwort null – dann wird nicht gefahren */
export const jogBed = (bed: Bed, mpos: readonly number[], wpos: readonly number[], box: Box | null = null): Bed | null =>
  jogRule(["jogBed", bed, mpos, wpos, box], null, r => r && (r.w === 0 || r.w === bed.w) && (r.h === 0 || r.h === bed.h));
/** Pfeil-Knopf-Schritt im Bett halten: nie weiter, nie in die andere Richtung; ohne Antwort null (nicht fahren) */
export const clampJog = (pos: number[], delta: number[], bed: Bed): { delta: number[]; clamped: number[] } | null =>
  jogRule(["clampJog", pos, delta, bed], null, r => r && Array.isArray(r.delta) && r.delta.length === delta.length &&
    r.delta.every((x: unknown, i: number) => num(x) && sameSign(x, delta[i]) && Math.abs(x) <= Math.abs(delta[i]) + EPS) &&
    Array.isArray(r.clamped) && r.clamped.every((i: unknown) => i === 0 || i === 1));
