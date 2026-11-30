/**
 * RUST SOFORT IM FENSTER (WebAssembly aus src-wasm – dieselben Dateien wie die App in src-tauri/src)
 *
 * Für Rechnungen, die nicht auf eine Antwort über die Tauri-Brücke warten können (mitten in einer Mausbewegung, beim
 * Tippen, beim Laden einer Liste). loadRustNow() lädt die Datei einmal beim Start; danach antwortet rustNow() sofort.
 * Ist sie (noch) nicht geladen, fehlt sie oder scheitert die Rechnung, gibt rustNow() null zurück – dann rechnet das
 * Fenster wie bisher. Nach einem Absturz in Rust wird die Datei im Hintergrund neu geladen (der Speicher könnte kaputt sein).
 */
type Exports = {
  memory: WebAssembly.Memory;
  wasm_alloc(len: number): number;
  wasm_free(ptr: number, len: number): void;
  wasm_call(cmdPtr: number, cmdLen: number, argPtr: number, argLen: number): number;
  wasm_call_raw(cmdPtr: number, cmdLen: number, dataPtr: number, dataLen: number): number;
  wasm_out_ptr(): number;
};

let mod: WebAssembly.Module | null = null;
let ex: Exports | null = null;
let loading: Promise<boolean> | null = null;
const enc = new TextEncoder(), dec = new TextDecoder();

async function instantiate(): Promise<boolean> {
  if (!mod) return false;
  const inst = await WebAssembly.instantiate(mod, {});
  ex = inst.exports as unknown as Exports;
  return true;
}

/** Datei laden (einmal); bytes: für Tests ohne Fenster */
export function loadRustNow(bytes?: BufferSource): Promise<boolean> {
  loading ??= (async () => {
    try {
      const data = bytes ?? await (await fetch(new URL("wasm/cnc_core.wasm", document.baseURI))).arrayBuffer();
      mod = await WebAssembly.compile(data);
      return await instantiate();
    } catch (e) {
      console.warn("Rust (WebAssembly) not loaded, the window calculates:", e);
      return false;
    }
  })();
  return loading;
}

/** geladen und bereit? */
export const rustNowReady = () => ex !== null;

function put(x: Exports, bytes: Uint8Array): number {
  const p = x.wasm_alloc(bytes.length);
  new Uint8Array(x.memory.buffer, p, bytes.length).set(bytes);
  return p;
}

/** Sofort in Rust rechnen; null = nicht verfügbar oder gescheitert (dann rechnet der Aufrufer selbst) */
export function rustNow<T>(cmd: string, args: unknown): T | null {
  return call<T>(cmd, enc.encode(JSON.stringify(args)), false);
}

/** Sofort in Rust; ohne WebAssembly oder wenn die Antwort nicht passt (ok), rechnet das Fenster (ts) */
export function nowOr<T>(cmd: string, args: unknown, ts: () => T, ok: (r: any) => boolean): T {
  const r = rustNow<T>(cmd, args);
  return r !== null && ok(r) ? r : ts();
}

/** wie rustNow, der Auftrag als Rohdaten (z. B. Koordinaten bitgenau für polyclip) */
export function rustNowRaw<T>(cmd: string, data: Uint8Array): T | null {
  return call<T>(cmd, data, true);
}

function call<T>(cmd: string, a: Uint8Array, raw: boolean): T | null {
  const x = ex;
  if (!x) return null;
  let cp = 0, ap = 0;
  const c = enc.encode(cmd);
  try {
    cp = put(x, c); ap = put(x, a);
    const n = raw ? x.wasm_call_raw(cp, c.length, ap, a.length) : x.wasm_call(cp, c.length, ap, a.length);
    const out = JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, x.wasm_out_ptr(), n)));
    x.wasm_free(cp, c.length); x.wasm_free(ap, a.length);
    if ("err" in out) { console.warn(`${cmd}: Rust (WebAssembly) refused – ${out.err}`); return null; }
    return out.ok as T;
  } catch (e) {
    // Absturz in Rust: diese Instanz nicht mehr benutzen, im Hintergrund eine frische holen
    console.warn(`${cmd}: Rust (WebAssembly) failed, the window calculates –`, e);
    ex = null;
    void instantiate().catch(() => {});
    return null;
  }
}
