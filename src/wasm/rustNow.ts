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
  wasm_call_bin?(cmdPtr: number, cmdLen: number, dataPtr: number, dataLen: number): number;
  // Drehbank-Simulation als Sitzung (fehlen in älteren Dateien)
  wasm_lathe_open?(ptr: number, len: number): number;
  wasm_lathe_frame?(i: number, frac: number, cut: number, seg: number): number;
  wasm_lathe_close?(): void;
};

let mod: WebAssembly.Module | null = null;
let ex: Exports | null = null;
let loading: Promise<boolean> | null = null;
const enc = new TextEncoder(), dec = new TextDecoder();

async function instantiate(): Promise<boolean> {
  if (!mod) return false;
  // die Uhr des Browsers für Rust (simcarve.rs rechnet je Schritt nur ein paar Millisekunden)
  const inst = await WebAssembly.instantiate(mod, { env: { cnc_now_ms: () => performance.now() } });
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

/** wie rustNow, aber ein Befehl, den die WebAssembly-Datei nicht kennt, ist kein Fehler (null, ohne Meldung) */
export function rustNowIfKnown<T>(cmd: string, args: unknown): T | null {
  return call<T>(cmd, enc.encode(JSON.stringify(args)), false, true);
}

/** Sofort in Rust; ohne WebAssembly oder wenn die Antwort nicht passt (ok), rechnet das Fenster (ts) */
export function nowOr<T>(cmd: string, args: unknown, ts: () => T, ok: (r: any) => boolean): T {
  const r = rustNow<T>(cmd, args);
  return r !== null && ok(r) ? r : ts();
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

const warned = new Set<string>();
/** Abweichung zwischen Rust und Fenster in die Konsole (einmal je Rechnung) */
export function warnDiffers(name: string, data: unknown) {
  if (warned.has(name)) return;
  warned.add(name);
  console.warn(`${name}: Rust (WebAssembly) differs from the window`, data);
}

/**
 * Beide rechnen; Rusts Antwort gilt nur, wenn sie genau gleich ist – sonst die des Fensters (und die Konsole sagt es).
 * Für Werte, die die Maschine verstellen oder fahren lassen (Nullpunkt-Befehle, Versatz, Fahrpläne).
 * pick: aus Rusts Antwort das Ergebnis holen (z. B. das erste einer Liste); label: Name für die Konsole.
 */
export function sureNow<T>(cmd: string, args: unknown, ts: () => T, label = cmd, pick: (r: any) => unknown = r => r): T {
  const w = ts(), r = rustNow<unknown>(cmd, args);
  if (r === null) return w;
  let x: unknown;
  try { x = pick(r); } catch { return w; }
  if (sameJson(x, w)) return x as T;
  warnDiffers(label, { args, window: w, rust: x });
  return w;
}

/**
 * Nur Rust: die Antwort aus Rust (pick wählt den Teil), sonst ein Fehler mit dem Namen – es gibt keine zweite Rechnung
 * im Fenster mehr. ok prüft, ob die Antwort brauchbar ist.
 */
export function rustOnly<T>(cmd: string, args: unknown, label = cmd, pick: (r: any) => unknown = r => r, ok: (x: any) => boolean = x => x !== null && x !== undefined): T {
  if (!ex) throw new Error(`${label}: Rust (WebAssembly) is not loaded`);
  const r = rustNow<unknown>(cmd, args);
  let x: unknown = null;
  if (r !== null) { try { x = pick(r); } catch { x = null; } }
  // ok entscheidet auch, ob „null“ eine gewollte Antwort ist (z. B. kein Befehl nötig)
  if (!ok(x)) throw new Error(`${label}: no answer from Rust (WebAssembly)`);
  return x as T;
}

/** Nach einer Rechnung des Fensters gleich in Rust nachrechnen (nur Konsole). false = WebAssembly nicht bereit */
export function checkAfterNow(cmd: string, args: unknown, want: unknown, label = cmd): boolean {
  if (!ex) return false;
  const r = rustNow<unknown>(cmd, args);
  if (r !== null && !sameJson(r, want)) warnDiffers(label, { args, window: want, rust: r });
  return true;
}

/** wie rustNow, der Auftrag als Rohdaten (z. B. Koordinaten bitgenau für polyclip) */
export function rustNowRaw<T>(cmd: string, data: Uint8Array): T | null {
  return call<T>(cmd, data, true);
}

function call<T>(cmd: string, a: Uint8Array, raw: boolean, quietUnknown = false): T | null {
  const x = ex;
  if (!x) return null;
  let cp = 0, ap = 0;
  const c = enc.encode(cmd);
  try {
    cp = put(x, c); ap = put(x, a);
    const n = raw ? x.wasm_call_raw(cp, c.length, ap, a.length) : x.wasm_call(cp, c.length, ap, a.length);
    const out = JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, x.wasm_out_ptr(), n)));
    x.wasm_free(cp, c.length); x.wasm_free(ap, a.length);
    if ("err" in out) {
      if (!(quietUnknown && String(out.err).startsWith("unknown command"))) console.warn(`${cmd}: Rust (WebAssembly) refused – ${out.err}`);
      return null;
    }
    return out.ok as T;
  } catch (e) {
    // Absturz in Rust: diese Instanz nicht mehr benutzen, im Hintergrund eine frische holen
    console.warn(`${cmd}: Rust (WebAssembly) failed, the window calculates –`, e);
    ex = null;
    void instantiate().catch(() => {});
    return null;
  }
}

// ---------------------------------------------------------------------------------------------------------------------
// DREHBANK-SIMULATION ALS SITZUNG (lathesim.rs): Rust hält den Stand, das Fenster holt je Bild die fertigen Netze.
// Es gibt eine Sitzung für alle; owner sagt, wem sie gerade gehört (eine zweite Ansicht öffnet sie neu für sich).
// ---------------------------------------------------------------------------------------------------------------------
export interface LatheTri { data: Float32Array; index: Uint32Array }
let latheOwner: object | null = null;
let latheInst: Exports | null = null;

/** Sitzung öffnen; null = geht nicht (dann rechnet das Fenster) */
export function latheOpen(owner: object, job: unknown): { grid: { z0: number; h: number; n: number }; warnings: number[] } | null {
  const x = ex;
  if (!x?.wasm_lathe_open) return null;
  let p = 0;
  const a = enc.encode(JSON.stringify(job));
  try {
    p = put(x, a);
    const n = x.wasm_lathe_open(p, a.length);
    const out = JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, x.wasm_out_ptr(), n)));
    x.wasm_free(p, a.length);
    if ("err" in out) { console.warn("lathe: Rust (WebAssembly) refused –", out.err); return null; }
    latheOwner = owner; latheInst = x;
    return out.ok;
  } catch (e) {
    console.warn("lathe: Rust (WebAssembly) failed, the window simulates –", e);
    ex = null; latheOwner = null;
    void instantiate().catch(() => {});
    return null;
  }
}

/** gehört die Sitzung noch owner (und lebt die Datei noch)? */
export const latheOwns = (owner: object) => latheOwner === owner && latheInst !== null && latheInst === ex;

/** Netze nach Bewegung i (Anteil frac); null = Sitzung gehört jemand anderem oder ist weg */
export function latheFrame(owner: object, i: number, frac: number, cut: boolean, seg = 72): { raw: LatheTri; done: LatheTri; face: LatheTri } | null {
  const x = ex;
  if (!x?.wasm_lathe_frame || !latheOwns(owner)) return null;
  try {
    const n = x.wasm_lathe_frame(i, frac, cut ? 1 : 0, seg);
    if (n < 24) return null;
    const base = x.wasm_out_ptr(), buf = x.memory.buffer, head = new Uint32Array(buf.slice(base, base + 24));
    let at = base + 24;
    const tri = (k: number): LatheTri => {
      const nd = head[2 * k], ni = head[2 * k + 1];
      const data = new Float32Array(buf.slice(at, at + 4 * nd)); at += 4 * nd;
      const index = new Uint32Array(buf.slice(at, at + 4 * ni)); at += 4 * ni;
      return { data, index };
    };
    const raw = tri(0), done = tri(1), face = tri(2);
    return at - base === n ? { raw, done, face } : null;
  } catch (e) {
    console.warn("lathe: Rust (WebAssembly) failed, the window simulates –", e);
    ex = null; latheOwner = null;
    void instantiate().catch(() => {});
    return null;
  }
}

/** Sitzung frei geben (nur wenn sie owner gehört) */
export function latheClose(owner: object) {
  if (!latheOwns(owner)) return;
  try { ex?.wasm_lathe_close?.(); } catch { /* egal */ }
  latheOwner = null;
}

/**
 * Rohdaten hinein, Rohdaten heraus (große Zahlenlisten): Antwort = JSON-Kopf + Listen als eigene Kopie (ArrayBuffer ab
 * Byte 0, damit Float32Array/Float64Array darauf passen). null = nicht verfügbar oder gescheitert (das Fenster rechnet).
 */
export function rustNowBin(cmd: string, data: Uint8Array): { head: any; body: ArrayBuffer } | null {
  const x = ex;
  if (!x?.wasm_call_bin) return null;
  let cp = 0, ap = 0;
  const c = enc.encode(cmd);
  try {
    cp = put(x, c); ap = put(x, data);
    const r = x.wasm_call_bin(cp, c.length, ap, data.length) >>> 0;
    x.wasm_free(cp, c.length); x.wasm_free(ap, data.length);
    const base = x.wasm_out_ptr();
    if (r & 0x80000000) {
      const out = JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, base, r & 0x7fffffff)));
      console.warn(`${cmd}: Rust (WebAssembly) refused – ${out.err}`);
      return null;
    }
    const all = x.memory.buffer.slice(base, base + r), hl = new DataView(all).getUint32(0, true);
    return { head: JSON.parse(dec.decode(new Uint8Array(all, 4, hl))), body: all.slice(4 + hl) };
  } catch (e) {
    console.warn(`${cmd}: Rust (WebAssembly) failed, the window calculates –`, e);
    ex = null;
    void instantiate().catch(() => {});
    return null;
  }
}
