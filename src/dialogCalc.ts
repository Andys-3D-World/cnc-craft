/**
 * RECHNUNG EINES DIALOGS MIT VORSCHAU – in der App in Rust („nur Rust“), sonst im Fenster
 *
 * Ein Generator-Dialog ruft bei jeder Änderung request(o). In der App rechnet Rust (Befehl cmd bzw. cmd(o), Auftrag args(o)) und
 * sein Ergebnis wird gezeigt (show) und eingefügt; das TypeScript (ts) rechnet nicht mehr mit. Dass beide gleich rechnen,
 * zeigen die Zwillings-Tests (tests/*Rust.test.ts und `cargo test`).
 * Immer nur eine Rechnung auf einmal: ändert sich während einer Rechnung etwas, kommt danach nur die neueste dran.
 * settle() wartet, bis das Ergebnis zu den letzten Einstellungen passt (für OK).
 * Das Fenster rechnet selbst, wenn es Rust nicht gibt (Vorschau im Browser, Tests), Rust einen Fehler meldet (ab dann
 * für diesen Dialog) oder in der Antwort eine Zahl fehlt (null – das TypeScript hat dort NaN, und so soll es bleiben).
 * Kennt das WebAssembly den Befehl (src-wasm/lib.rs), rechnet zuerst dieses – sofort, in der App und in der Vorschau.
 * Bei Generatoren ohne TypeScript-Fassung ist ts nur noch rustOnly(cmd): dann gibt es eine Meldung statt einer Rechnung.
 */
import { hasNull, importInApp, isErr } from "./importers/importRust";
import { rustNowIfKnown } from "./wasm/rustNow";

export interface DialogCalc<O, R> {
  /** neue Einstellungen: rechnen (sind sie dieselben wie beim letzten Ergebnis, wird es nur neu gezeigt) */
  request(o: O): void;
  /** warten, bis das Ergebnis zu den letzten Einstellungen passt – null: keins (die Rechnung ist gescheitert) */
  settle(): Promise<{ r: R; o: O } | null>;
  /** letztes fertiges Ergebnis (null: noch keins) */
  readonly last: R | null;
  /** Einstellungen ungültig (der Dialog zeigt das selbst): nichts rechnen, späte Antworten nicht zeigen, settle() gibt null */
  drop(): void;
  /** Dialog zu: späte Antworten werden nicht mehr gezeigt */
  close(): void;
}

export function dialogCalc<O, R>(cmdOf: string | ((o: O) => string), args: (o: O) => Record<string, unknown>, ts: (o: O) => R, show: (r: R, o: O) => void,
  opts: { usable?: (r: R) => boolean } = {}): DialogCalc<O, R> {
  let inRust = importInApp();
  const dev = !!(import.meta as any).env?.DEV;
  let told = false, closed = false;
  let want: { o: O; key: string } | null = null;
  let have: { r: R; o: O; key: string } | null = null;
  let failedKey: string | null = null;
  let busy: Promise<void> | null = null;

  const compute = async (o: O): Promise<R> => {
    const cmd = typeof cmdOf === "string" ? cmdOf : cmdOf(o);
    // sofort im WebAssembly (dieselben Rust-Dateien wie die App)
    const w = rustNowIfKnown<R>(cmd, args(o));
    if (w !== null && !isErr(w) && (opts.usable ? opts.usable(w) : !hasNull(w))) return w;
    if (!inRust) return ts(o);
    const { invoke } = await import("@tauri-apps/api/core");
    let r: R;
    try { r = await invoke<R>(cmd, args(o)); }
    catch (e) { console.warn(`${cmd}: failed in Rust, the window calculates from now on –`, e); inRust = false; return ts(o); }
    // { err } = Rust ist an der Stelle gescheitert, an der das TypeScript eine Ausnahme wirft: das Fenster rechnet (und wirft)
    if (isErr(r)) return ts(o);
    // gar keine Antwort (null): bei manchen Befehlen gewollt („passt nicht“) – das Fenster sagt, was es heißt
    if (r === null) return ts(o);
    // usable ersetzt die Suche nach null, wo null gewollt sein kann (z. B. Felder der Formen aus der Zeichnung)
    if (opts.usable ? !opts.usable(r) : hasNull(r)) { console.warn(`${cmd}: a number is missing in Rust's answer, the window calculates this one`); return ts(o); }
    // beim Entwickeln einmal je Dialog im Terminal: ab jetzt rechnet Rust
    if (dev && !told) { told = true; void invoke("dev_log", { text: `${cmd}: calculated in Rust, the TypeScript did not run` }).catch(() => {}); }
    return r;
  };

  const run = (): Promise<void> => {
    busy ??= (async () => {
      await null; // erst nach dem Merken in busy weiter
      try {
        while (!closed && want && want.key !== have?.key && want.key !== failedKey) {
          const w = want;
          try {
            const r = await compute(w.o);
            if (closed) return;
            have = { r, o: w.o, key: w.key };
            failedKey = null;
          } catch (e) {
            // wie früher ein Fehler im Fenster: nichts Neues zu zeigen – und kein altes Ergebnis zum Einfügen
            console.error(`${typeof cmdOf === "string" ? cmdOf : cmdOf(w.o)}:`, e);
            have = null;
            failedKey = w.key;
            continue;
          }
          if (want?.key === w.key) show(have.r, w.o); // Zwischenstände nicht zeigen
        }
      } finally { busy = null; }
    })();
    return busy;
  };

  return {
    request(o) {
      if (closed) return;
      const key = JSON.stringify(o);
      want = { o, key };
      if (!busy && have && have.key === key) { show(have.r, o); return; }
      void run();
    },
    async settle() {
      while (!closed && (busy || (want && want.key !== have?.key && want.key !== failedKey))) await run();
      return want && have && want.key === have.key ? { r: have.r, o: have.o } : null;
    },
    get last() { return have?.r ?? null; },
    drop() { want = null; },
    close() { closed = true; }
  };
}

/** Für Generatoren, die es nur noch in Rust gibt: statt einer Rechnung im Fenster ein Fehler mit der übersetzten Meldung */
export function rustOnly<O, R>(cmd: string): (o: O) => R {
  return () => { throw new Error(`${cmd}: Rust (WebAssembly) is not available`); };
}
