/**
 * MATERIALABTRAG DER SIMULATION IN RUST (App) – simcarve.rs, Befehle live_carve_open / _step / _close
 *
 * In der App rechnet nicht mehr das Fenster, sondern Rust: Es hält den Rechenstand, rechnet je Anfrage höchstens ein paar
 * Millisekunden weiter (auf einem eigenen Faden – das Fenster bleibt flüssig) und schickt nur die geänderten Kacheln
 * (64 × 64 Zellen) des Höhenrasters. Das Fenster schreibt sie in seine Kopie (LiveCarve.h) und zeichnet. Springt die
 * Simulation zurück, fängt Rust von vorn an (es ist schnell genug). Rechnet Rust gleich wie das Fenster? Ja:
 * tests/simCarveRust.test.ts und `cargo test simcarve` (auch in kleinen Schritten).
 *
 * Vorschau im Browser: dieselbe Sitzung im WebAssembly (WasmCarve) – je Bild ein kurzer Schritt (die Uhr dafür gibt
 * rustNow.ts beim Laden mit). Klappt das Öffnen nicht (Rust fehlt, Programm zu groß, andere Rastermaße), rechnet das
 * Fenster nichts mehr selbst: das Material bleibt dann unberührt, die Konsole sagt warum.
 */
import type { SimProgram } from "./gcodeParser.ts";
import type { LiveCarve, LiveCarveOptions, RemoteCarve } from "./simCarve.ts";
import { liveCarveBody } from "./simCarveRust.ts";
import { importInApp } from "../importers/importRust.ts";
import { rustNow, rustNowBin, rustNowRaw, rustNowReady } from "../wasm/rustNow.ts";

type Pos = { i: number; u: number };
const same = (a: Pos, b: Pos) => a.i === b.i && Math.abs(a.u - b.u) < 1e-9;
/** so lange rechnet Rust je Anfrage (Millisekunden) – läuft neben dem Fenster, hält es nicht auf */
const STEP_MS = 25;
/** beim Aufholen: Rust rechnet gleich weiter, ohne auf das nächste Bild zu warten – in längeren Schritten (weniger Hin und
 *  Her, jede geänderte Kachel nur einmal je Schritt) und höchstens so viele Antworten auf Vorrat */
const CHAIN_MS = 80, MAX_QUEUED = 4;

/** Platzhalter, solange Rust die Sitzung öffnet */
class Opening implements RemoteCarve {
  target: Pos = { i: 0, u: 0 };
  setTarget(i: number, u: number) { this.target = { i, u }; }
  pump(): boolean { return false; }
  get busy() { return true; }
  get progress() { return 0; }
  close() { /* nichts offen */ }
}

class RustCarve implements RemoteCarve {
  private target: Pos;
  private at: Pos = { i: 0, u: 0 };
  private asked: Pos | null = null;   // Ziel der letzten Anfrage
  private lastBusy = true;            // Rust war bei der letzten Antwort noch nicht am Ziel
  private startI = 0;
  private inFlight = false;
  private ready: ArrayBuffer[] = [];
  private failed = false;
  private closed = false;

  private readonly id: number;
  constructor(id: number, target: Pos) { this.id = id; this.target = target; }

  setTarget(i: number, u: number) {
    this.target = { i, u };
    this.startI = this.at.i;
  }

  get busy(): boolean {
    return this.inFlight || this.ready.length > 0 || this.lastBusy || !this.asked || !same(this.asked, this.target);
  }

  get progress(): number {
    const span = this.target.i - this.startI;
    return span > 0 ? Math.max(0, Math.min(1, (this.at.i - this.startI) / span)) : 1;
  }

  pump(c: LiveCarve): boolean {
    if (this.failed) {
      // Rust antwortet nicht mehr: Material wieder unberührt, nichts rechnet weiter
      c.setRemote(null);
      c.h.fill(0);
      c.dirty = [0, 0, c.nx, c.ny];
      c.allTouched = true;
      return true;
    }
    let changed = false;
    // alle Antworten der Reihe nach einarbeiten (Rust hat inzwischen weitergerechnet)
    while (this.ready.length) {
      const buf = this.ready.shift()!;
      // eine Antwort, die nicht passt, darf die Zeichen-Schleife nicht anhalten
      try { changed = this.apply(c, buf) || changed; } catch (e) { console.warn("live carve: answer from Rust not readable – the material stays uncut", e); this.failed = true; this.ready = []; return changed; }
    }
    if (!this.inFlight && !this.closed && (this.lastBusy || !this.asked || !same(this.asked, this.target))) this.ask();
    return changed;
  }

  private ask() {
    this.inFlight = true;
    void (async () => {
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        let ms = STEP_MS;
        for (;;) {
          const t = { ...this.target };
          this.asked = t;
          const buf = await invoke<ArrayBuffer>("live_carve_step", { id: this.id, i: t.i, u: t.u, ms });
          if (this.closed) return;
          this.ready.push(buf);
          // noch nicht am Ziel, oder die Simulation ist inzwischen weitergelaufen: gleich weiterrechnen lassen (nicht aufs
          // nächste Bild warten). Fertig ist es erst, wenn Rust am aktuellen Ziel steht
          if (this.failed || this.ready.length >= MAX_QUEUED || (same(t, this.target) && !stillBusy(buf))) break;
          ms = CHAIN_MS;
        }
      } catch (e) {
        console.warn("live carve in Rust stopped – the material stays uncut", e);
        this.failed = true;
      } finally {
        this.inFlight = false;
      }
    })();
  }

  /** Antwort einarbeiten: Lage, geänderte Kacheln (64 × 64 Zellen) ins Raster, Warnungen */
  private apply(c: LiveCarve, buf: ArrayBuffer): boolean {
    const hl = new DataView(buf).getUint32(0, true);
    const head = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, hl))) as StepHead;
    const at = 4 + hl;
    // die Höhen beginnen nicht immer auf einer durch 4 teilbaren Stelle: dann einmal umkopieren
    const f32 = at % 4 === 0 ? new Float32Array(buf, at) : new Float32Array(buf.slice(at));
    this.at = { i: head.at[0], u: head.at[1] };
    this.lastBusy = head.busy;
    return applyStep(c, head, f32);
  }

  close() {
    if (this.closed) return;
    this.closed = true;
    void import("@tauri-apps/api/core").then(({ invoke }) => invoke("live_carve_close", { id: this.id })).catch(() => {});
  }
}

type StepHead = { at: [number, number]; busy: boolean; chunks: number[]; warnings: { line: number; kind: "rapid" | "spindleOff" | "shank" | "holder" }[] | null };

/** Ist Rust nach dieser Antwort noch nicht am Ziel? (nur den kurzen Kopf lesen) */
function stillBusy(buf: ArrayBuffer): boolean {
  try {
    const hl = new DataView(buf).getUint32(0, true);
    return (JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, hl))) as StepHead).busy === true;
  } catch { return false; }
}

/** geänderte Kacheln (64 × 64 Zellen) ins Raster, Warnungen; true = Raster geändert */
function applyStep(c: LiveCarve, head: StepHead, f32: Float32Array): boolean {
  if (head.warnings) { c.warnings = head.warnings; c.warnVersion++; }
  if (!head.chunks.length) return false;
  const { nx, ny } = c;
  let k = 0, i0 = nx, j0 = ny, i1 = 0, j1 = 0;
  for (const key of head.chunks) {
    const ci = key & 65535, cj = key >>> 16;
    const a0 = ci * 64, a1 = Math.min(nx, a0 + 64), b0 = cj * 64, b1 = Math.min(ny, b0 + 64), w = a1 - a0;
    for (let j = b0; j < b1; j++) { c.h.set(f32.subarray(k, k + w), j * nx + a0); k += w; }
    c.chunkTouched.add(key);
    i0 = Math.min(i0, a0); j0 = Math.min(j0, b0); i1 = Math.max(i1, a1); j1 = Math.max(j1, b1);
  }
  // Ausschnitt fürs Hochladen (wie markDirty im Fenster)
  const d = c.dirty;
  c.dirty = d ? [Math.min(d[0], i0), Math.min(d[1], j0), Math.max(d[2], i1), Math.max(d[3], j1)] : [i0, j0, i1, j1];
  return true;
}

/** so lange rechnet Rust im WebAssembly je Bild (Millisekunden) – das Fenster wartet so lange, darum kurz */
const WASM_STEP_MS = 10;

/** Browser: dieselbe Rust-Sitzung im WebAssembly, je Bild ein kurzer Schritt (gleich im Fenster, ohne Warten) */
class WasmCarve implements RemoteCarve {
  private target: Pos;
  private at: Pos = { i: 0, u: 0 };
  private asked: Pos | null = null;
  private lastBusy = true;
  private startI = 0;
  private failed = false;
  private closed = false;

  private readonly id: number;
  constructor(id: number, target: Pos) { this.id = id; this.target = target; }

  setTarget(i: number, u: number) {
    this.target = { i, u };
    this.startI = this.at.i;
  }

  get busy(): boolean { return this.lastBusy || !this.asked || !same(this.asked, this.target); }

  get progress(): number {
    const span = this.target.i - this.startI;
    return span > 0 ? Math.max(0, Math.min(1, (this.at.i - this.startI) / span)) : 1;
  }

  pump(c: LiveCarve): boolean {
    if (this.failed || this.closed) return false;
    if (!this.busy) return false;
    const t = { ...this.target };
    const r = rustNowBin("live_carve_step", new TextEncoder().encode(JSON.stringify({ id: this.id, i: t.i, u: t.u, ms: WASM_STEP_MS })));
    if (!r) {
      // Rust antwortet nicht mehr: Material wieder unberührt, nichts rechnet weiter
      console.warn("live carve in Rust (WebAssembly) stopped – the material stays uncut");
      this.failed = true;
      c.setRemote(null);
      c.h.fill(0);
      c.dirty = [0, 0, c.nx, c.ny];
      c.allTouched = true;
      return true;
    }
    const head = r.head as StepHead;
    this.asked = t;
    this.at = { i: head.at[0], u: head.at[1] };
    this.lastBusy = head.busy;
    return applyStep(c, head, new Float32Array(r.body));
  }

  close() {
    if (this.closed) return;
    this.closed = true;
    rustNow("live_carve_close", { id: this.id });
  }
}

const near = (a: number, b: number) => Math.abs(a - b) <= 1e-9 * (1 + Math.abs(a));
type CarveInfo = { nx: number; ny: number; x0: number; y0: number; cell: number; T: number };
const sameGrid = (c: LiveCarve, f: CarveInfo | undefined) =>
  !!f && f.nx === c.nx && f.ny === c.ny && near(f.x0, c.x0) && near(f.y0, c.y0) && near(f.cell, c.cell) && near(f.T, c.T);

/**
 * In der App: Rust rechnet den Materialabtrag dieses LiveCarve. Bis Rust bereit ist, wartet das Raster; geht es nicht,
 * bleibt das Material unberührt.
 */
export function carveInRust(c: LiveCarve, p: SimProgram, o: LiveCarveOptions): void {
  const body = liveCarveBody(p, o, [0, 0], undefined, true); // Zeilen als Text: spart eine JSON-Liste aller Zeilen
  if (!body) return;
  if (!importInApp()) {
    // Browser: Sitzung im WebAssembly, sofort
    if (!rustNowReady()) return;
    const r = rustNowRaw<{ id: number | null; info?: CarveInfo }>("live_carve_open", body);
    if (!r || r.id === null) return;
    if (!sameGrid(c, r.info)) { rustNow("live_carve_close", { id: r.id }); console.warn("live carve: Rust grid differs from the window's – the material stays uncut"); return; }
    c.setRemote(new WasmCarve(r.id, { i: 0, u: 0 }));
    return;
  }
  const opening = new Opening();
  c.setRemote(opening);
  void (async () => {
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const r = await invoke<{ id: number | null; info?: CarveInfo }>("live_carve_open", body);
      if (c.remote !== opening) { if (r.id !== null) await invoke("live_carve_close", { id: r.id }); return; }
      const f = r.info;
      if (r.id === null || !sameGrid(c, f)) {
        if (r.id !== null) await invoke("live_carve_close", { id: r.id });
        console.warn("live carve: Rust grid differs from the window's – the material stays uncut");
        c.setRemote(null);
        return;
      }
      c.setRemote(new RustCarve(r.id, opening.target));
      // beim Entwickeln im Terminal sichtbar: ab jetzt rechnet Rust (kein Vergleich mehr mit dem TypeScript)
      if ((import.meta as any).env?.DEV) void invoke("dev_log", { text: `live carve: material removal computed in Rust (${c.nx} × ${c.ny} cells), the window only draws` }).catch(() => {});
    } catch (e) {
      console.warn("live carve: Rust not available – the material stays uncut", e);
      if (c.remote === opening) c.setRemote(null);
    }
  })();
}
