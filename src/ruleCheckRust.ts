/**
 * KLEINE REGELN: RUST ENTSCHEIDET IM FENSTER (src-tauri/src/rules.rs, als WebAssembly über src/wasm/rustNow.ts)
 *
 * ruleNow(): Rust rechnet sofort, eine Antwort gilt nur, wenn sie die Prüfung des Aufrufers besteht – sonst rechnet das
 * Fenster wie bisher (auch ohne WebAssembly, in der Vorschau und in den Tests).
 * ruleMust(): für Regeln, bei denen eine falsche Antwort Schaden machen könnte (Drehrichtung, Nullpunkt, Laserwerte,
 * Frästiefen): nur Rust; ohne brauchbare Antwort eine Ausnahme – dann wird nichts gesendet und kein G-Code erzeugt.
 * checkNow(): nur der Stopp-Knopf. Er entscheidet im Fenster und sendet sofort; Rust rechnet erst danach nach.
 * Rust schickt nichts an die Maschine. Eine Abweichung steht in der Konsole (einmal je Rechnung).
 */
import { rustNow, sameJson, warnDiffers } from "./wasm/rustNow.ts";
export { sameJson };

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

/** Nur Rust rechnet; nur eine Antwort, die ok() besteht, gilt – sonst `none` (nichts), und die Konsole sagt es */
export function ruleNow<T>(call: unknown[], none: T, ok: (r: any) => boolean): T {
  const x = callNow("rules_check", call);
  if (x !== undefined && ok(x)) return x as T;
  console.warn(`rule ${String(call[0])}: no usable answer from Rust (WebAssembly)`);
  return none;
}

/**
 * Nur Rust; nur eine Antwort, die ok() besteht, gilt – sonst eine Ausnahme (der Aufrufer sendet dann nichts und erzeugt
 * keinen G-Code). Für Regeln, bei denen eine falsche Antwort Schaden machen könnte (Drehrichtung, Nullpunkt, Laserwerte).
 */
export function ruleMust<T>(call: unknown[], ok: (r: any) => boolean): T {
  const x = callNow("rules_check", call);
  if (x !== undefined && ok(x)) return x as T;
  throw new Error(`rule ${String(call[0])}: no usable answer from Rust (WebAssembly)`);
}

const differs = (call: unknown[], w: unknown, x: unknown) => warnDiffers(String(call[0]), { call, window: w, rust: x });

/**
 * Für den Stopp-Knopf: Er entscheidet im Fenster und sendet SOFORT (nichts darf ihn aufhalten, auch kein Rust).
 * Gleich danach rechnet Rust dieselbe Entscheidung nach; eine Abweichung steht in der Konsole (einmal je Rechnung).
 */
export function checkNow(cmd: "rules_check" | "jog_rules_check", call: unknown[], result: unknown) {
  const x = callNow(cmd, call);
  if (x !== undefined && !sameJson(x, result)) differs(call, result, x);
}
