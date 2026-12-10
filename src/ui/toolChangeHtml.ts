/**
 * WERKZEUGWECHSEL-FENSTER (schwebt unten rechts) als HTML – für ui/toolChangeDialog.ts, ohne Fenster, damit es auch
 * in Tests läuft. Welche Knöpfe und Hinweise zu welchem Schritt gehören, entscheidet Rust (src-wasm/tcfloat.rs, Befehl
 * tc_float); ohne Antwort bleibt der Stopp-Knopf (emergency) – das Fenster wartet nie.
 * Die Texte (mit Zahlen, Zoll …) setzt das Fenster vorher ein. Bis auf „Abgebrochen“ hat jeder Schritt den Stopp-Knopf.
 * tests/tcFloatRust.test.ts
 */
import { rustNow } from "../wasm/rustNow.ts";
import { escapeAttr as esc } from "../i18n/htmlEsc.ts";

/** fertige Texte für das Fenster (alle, egal welcher Schritt – Rust/TS nehmen, was sie brauchen) */
export interface TcTexts {
  title: string; tool: string; step: string; resDelta: string; resPlate: string; resSpindle: string;
  stepText: string; stepHint: string;
  stop: string; plateNow: string; resume: string; measure: string; skip: string; probe: string; retry: string;
  removed: string; magStep: string; close: string;
}
export interface TcView {
  st: string;          // TcState
  drift: boolean;      // Nachmessen (Wärmegang)
  grbl: boolean;       // GRBL: „Platte jetzt“ beim Wechsel von Hand
  delta: boolean;      // Längenunterschied gemessen
  zSet: boolean;       // Z an der Platte gesetzt
  spindle: boolean;    // Spindel geht beim Weitermachen wieder an
  msg: string;         // letzter Fehler / Abbruchgrund ("" = keiner)
  tx: TcTexts;
}

export function tcFloatHtml(v: TcView): string {
  try {
    const r = rustNow<{ html: string }>("tc_float", v);
    if (r && typeof r.html === "string" && (v.st === "aborted" || r.html.includes('id="tc-b-stop"'))) return r.html;
  } catch { /* Notfassung */ }
  return emergency(v);
}

/** Notfassung ohne Rust (mitten im Wechsel abgestürzt): nur Titel, Schritt und der Stopp-Knopf – weiter geht es so nicht */
function emergency(v: TcView): string {
  const b = v.st === "aborted" ? `<button id="tc-b-close" class="btn-secondary">${esc(v.tx.close)}</button>`
    : `<button id="tc-b-stop" class="btn-secondary dlg-danger">⏹ ${esc(v.tx.stop)}</button>`;
  return `<h3>${esc(v.tx.title)}</h3><div class="tc-step">${esc(v.tx.step)}</div><div class="dlg-buttons tc-buttons">${b}</div>`;
}
