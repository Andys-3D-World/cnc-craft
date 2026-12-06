/**
 * WERKZEUGWECHSEL-FENSTER (schwebt unten rechts) als HTML – für ui/toolChangeDialog.ts, ohne Fenster, damit es auch
 * in Tests läuft. Welche Knöpfe und Hinweise zu welchem Schritt gehören, entscheidet Rust (src-wasm/tcfloat.rs, Befehl
 * tc_float); tcFloatHtmlTs ist die bisherige Fassung und springt ein, wenn Rust nicht antwortet – das Fenster wartet nie.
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

/** Schritte, in denen die Maschine selbst fährt (Anzeige „läuft“) */
export const TC_BUSY = ["atc", "parking", "measureRef", "travel", "probing", "returning"];

export function tcFloatHtml(v: TcView): string {
  try {
    const r = rustNow<{ html: string }>("tc_float", v);
    // Sicherheitsnetz: fehlt der Stopp-Knopf, wo er hingehört, nimmt das Fenster die bisherige Fassung
    if (r && typeof r.html === "string" && (v.st === "aborted" || r.html.includes('id="tc-b-stop"'))) return r.html;
  } catch { /* bisherige Fassung */ }
  return tcFloatHtmlTs(v);
}

export function tcFloatHtmlTs(v: TcView): string {
  const st = v.st, x = v.tx;
  const btn = (id: string, label: string, cls = "btn-secondary") => `<button id="${id}" class="${cls}">${label}</button>`;
  const stop = btn("tc-b-stop", "⏹ " + x.stop, "btn-secondary dlg-danger");
  let buttons = "";
  switch (st) {
    case "manual":
      buttons = (v.grbl ? btn("tc-b-plate", "⊥ " + x.plateNow) : "") + btn("tc-b-mresume", "▶ " + x.resume, "btn-primary") + stop; break;
    case "waitSwap": buttons = btn("tc-b-go", "📏 " + x.measure, "btn-primary") + btn("tc-b-skip", x.skip) + stop; break;
    case "waitPlate": buttons = btn("tc-b-go", "⊥ " + x.probe, "btn-primary") + btn("tc-b-skip", x.skip) + stop; break;
    case "failed": buttons = btn("tc-b-go", "↻ " + x.retry, "btn-primary") + btn("tc-b-skip", x.skip) + stop; break;
    case "waitRemove": buttons = btn("tc-b-go", "✓ " + x.removed, "btn-primary") + stop; break;
    case "waitResume": buttons = btn("tc-b-go", "▶ " + x.resume, "btn-primary") + stop; break;
    case "atcStep": buttons = btn("tc-b-go", "▶ " + x.magStep, "btn-primary") + stop; break;
    case "aborted": buttons = btn("tc-b-close", x.close); break;
    default: buttons = stop;
  }
  const extra = st === "waitResume"
    ? (v.delta ? `<div class="tc-result">${esc(x.resDelta)}</div>` : v.zSet ? `<div class="tc-result">${esc(x.resPlate)}</div>` : "")
      + (v.spindle ? `<div class="dlg-hint">${esc(x.resSpindle)}</div>` : "")
    : st === "atcStep" ? `<div class="tc-result">${esc(x.stepText)}</div><div class="dlg-hint">${esc(x.stepHint)}</div>` : "";
  return `
    <h3>${v.drift ? "🌡" : "🔧"} ${esc(x.title)}</h3>
    <div class="tc-tool">${esc(x.tool)}</div>
    <div class="tc-step${TC_BUSY.includes(st) ? " tc-busy" : ""}">${esc(x.step)}</div>
    ${v.msg ? `<div class="tc-msg">⚠ ${esc(v.msg)}</div>` : ""}
    ${extra}
    ${st === "waitPlate" || st === "waitSwap" || st === "failed" ? `<div class="pr-live" id="tc-live"></div>` : ""}
    <div class="dlg-buttons tc-buttons">${buttons}</div>`;
}
