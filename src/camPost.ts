/**
 * SCHRITTE NACH DEM G-CODE (Bogen-Glättung, Sperrzonen, Drehachse) UND DIE DREHBANK – gerechnet in Rust
 *
 * Nach dem G-Code der Formen laufen in cam.ts noch Schritte über den fertigen Text: Bogen-Glättung (arcFit.ts),
 * Sperrzonen (keepOut.ts), Drehachse (rotaryWrap.ts). Jeder fragt Rust (src-tauri/src/…): in der App über die Brücke
 * (runPostRust), sonst sofort als WebAssembly (runPostNow). Die Fassung im Fenster (ts) ruft dieselbe Rechnung als
 * WebAssembly. Die Drehbank (latheGen) läuft genauso, aber streng: ohne Antwort aus Rust gibt es keinen G-Code (RustRefused).
 */
import { askRustNow } from "./gcodeRust.ts";

// ---- Schritte nach dem G-Code: einmal beschrieben, zwei Treiber ----

/**
 * Ein Schritt nach dem G-Code fragt „rechne mir das“: Befehl in Rust, seine Angaben, und wie das Fenster ihn rechnet.
 * Die Schritte selbst stehen einmal in cam.ts (finishGen, als Generator: `const r = yield req`); wer antwortet,
 * entscheidet der Treiber – so können Fenster- und Rust-Weg nicht auseinanderlaufen.
 */
export interface PostReq {
  cmd: string;
  /** Angaben für Rust – oder eine Funktion, die sie baut (nur wenn Rust gefragt wird) */
  args: Record<string, unknown> | (() => Record<string, unknown>);
  ts: () => any;
  /** Rusts Antwort in die Form bringen, die ts() liefert (z. B. Meldungen als Text) */
  adapt?: (rust: any) => any;
}
const argsOf = (q: PostReq) => (typeof q.args === "function" ? q.args() : q.args);
export type PostGen<T> = Generator<PostReq, T, any>;

/** Fenster: jeder Schritt nimmt seine Fassung im Fenster (ts) */
export function runPostSync<T>(gen: PostGen<T>): T {
  let it = gen.next();
  while (!it.done) it = gen.next(it.value.ts());
  return it.value;
}

/** Rust hat einen Schritt abgelehnt und das Fenster soll ihn nicht selbst rechnen (runPostRust mit strict) */
export class RustRefused extends Error {
  readonly cmd: string;
  readonly why: string;
  constructor(cmd: string, why: string) { super(`${cmd}: ${why}`); this.cmd = cmd; this.why = why; }
}

/**
 * App („nur Rust“): jeder Schritt rechnet in Rust. Scheitert Rust bei einem Schritt, rechnet das Fenster diesen einen.
 * onFallback bekommt den Grund (für das Terminal). strict: kein Rechnen im Fenster – dann kommt RustRefused.
 */
export async function runPostRust<T>(gen: PostGen<T>, onFallback: (cmd: string, why: string) => void = () => {}, strict = false): Promise<T> {
  const { askRust } = await import("./gcodeRust.ts");
  let it = gen.next();
  while (!it.done) {
    const q = it.value;
    let args: Record<string, unknown> | { no: string };
    try { args = argsOf(q); } catch (e) { args = { no: "job failed: " + String(e) }; }
    const a = await askRust<any>(q.cmd, args, j => j, r => !!r && typeof r === "object");
    let r: any;
    if (a.ok) r = q.adapt ? q.adapt(a.r) : a.r;
    else if (strict) throw new RustRefused(q.cmd, a.no);
    else { onFallback(q.cmd, a.no); r = q.ts(); }
    it = gen.next(r);
  }
  return it.value;
}

/** wie runPostRust, aber sofort: Rust als WebAssembly (für generateGcode() ohne Warten) */
export function runPostNow<T>(gen: PostGen<T>, strict = false): T {
  let it = gen.next();
  while (!it.done) {
    const q = it.value;
    let args: Record<string, unknown> | { no: string };
    try { args = argsOf(q); } catch (e) { args = { no: "job failed: " + String(e) }; }
    const a = askRustNow<any>(q.cmd, args, j => j, r => !!r && typeof r === "object");
    let r: any;
    if (a.ok) r = q.adapt ? q.adapt(a.r) : a.r;
    else if (strict) throw new RustRefused(q.cmd, a.no);
    else r = q.ts();
    it = gen.next(r);
  }
  return it.value;
}
