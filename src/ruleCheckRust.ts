/**
 * KLEINE REGELN: RUST ENTSCHEIDET IM FENSTER (src-tauri/src/rules.rs, als WebAssembly über src/wasm/rustNow.ts)
 *
 * ruleNow(): Rust rechnet sofort, eine Antwort gilt nur, wenn sie die Prüfung des Aufrufers besteht – sonst rechnet das
 * Fenster wie bisher (auch ohne WebAssembly, in der Vorschau und in den Tests).
 * ruleSure(): für Regeln, bei denen eine falsche, aber gültig aussehende Antwort Schaden machen könnte (Drehrichtung,
 * Nullpunkt, Laserwerte, Frästiefen): beide rechnen, Rusts Antwort gilt nur, wenn sie gleich ist.
 * checkNow(): nur der Stopp-Knopf. Er entscheidet im Fenster und sendet sofort; Rust rechnet erst danach nach.
 * Rust schickt nichts an die Maschine. Eine Abweichung steht in der Konsole (einmal je Rechnung).
 */
import { rustNow } from "./wasm/rustNow.ts";

/** nur endliche Zahlen: NaN/±Unendlich kämen über JSON als null an */
function finite(v: unknown, depth = 0): boolean {
  if (typeof v === "number") return Number.isFinite(v);
  if (depth > 6 || !v || typeof v !== "object") return true;
  return Object.values(v as Record<string, unknown>).every(x => finite(x, depth + 1));
}

/**
 * Einen Aufruf sofort in Rust (WebAssembly) rechnen. undefined = Rust fehlt, hat abgelehnt, oder der Aufruf enthält
 * Zahlen, die JSON nicht kennt (NaN, Unendlich) – dann rechnet der Aufrufer im Fenster.
 */
export function callNow(cmd: "rules_check" | "jog_rules_check", call: unknown[]): unknown {
  if (!finite(call)) return undefined;
  const r = rustNow<unknown[]>(cmd, { calls: [call] });
  return Array.isArray(r) && r.length === 1 ? r[0] : undefined;
}

/** Gleicher Inhalt wie über JSON (Reihenfolge der Schlüssel egal, undefined fällt weg wie bei JSON) */
export function sameJson(a: unknown, b: unknown): boolean {
  const canon = (v: unknown): unknown => {
    if (Array.isArray(v)) return v.map(x => (x === undefined ? null : canon(x)));
    if (!v || typeof v !== "object") return v === undefined ? null : v;
    const o: Record<string, unknown> = {};
    for (const k of Object.keys(v).sort()) { const x = (v as Record<string, unknown>)[k]; if (x !== undefined) o[k] = canon(x); }
    return o;
  };
  try { return JSON.stringify(canon(a)) === JSON.stringify(canon(b)); } catch { return false; }
}

/** Rust rechnet; nur eine Antwort, die ok() besteht, gilt – sonst rechnet das Fenster (ts) */
export function ruleNow<T>(call: unknown[], ts: () => T, ok: (r: any) => boolean): T {
  const x = callNow("rules_check", call);
  return x !== undefined && ok(x) ? x as T : ts();
}

/**
 * Beide rechnen; Rusts Antwort gilt nur, wenn sie genau gleich ist – sonst die des Fensters, und die Konsole sagt es.
 * Für Regeln, bei denen eine falsche, aber gültig aussehende Antwort Schaden machen könnte (Drehrichtung, Nullpunkt).
 */
export function ruleSure<T>(call: unknown[], ts: () => T): T {
  const w = ts(), x = callNow("rules_check", call);
  if (x === undefined) return w;
  if (sameJson(x, w)) return x as T;
  differs(call, w, x);
  return w;
}

const warned = new Set<string>();
function differs(call: unknown[], w: unknown, x: unknown) {
  const name = String(call[0]);
  if (warned.has(name)) return;
  warned.add(name);
  console.warn(`${name}: Rust (WebAssembly) differs from the window`, { call, window: w, rust: x });
}

/**
 * Für den Stopp-Knopf: Er entscheidet im Fenster und sendet SOFORT (nichts darf ihn aufhalten, auch kein Rust).
 * Gleich danach rechnet Rust dieselbe Entscheidung nach; eine Abweichung steht in der Konsole (einmal je Rechnung).
 */
export function checkNow(cmd: "rules_check" | "jog_rules_check", call: unknown[], result: unknown) {
  const x = callNow(cmd, call);
  if (x !== undefined && !sameJson(x, result)) differs(call, result, x);
}
