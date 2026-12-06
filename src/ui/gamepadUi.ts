/**
 * GAMEPAD-ABSCHNITT (Reiter „Maschine“): Oberfläche und Live-Anzeige ohne Fenster – für ui/gamepadPanel.ts, damit es
 * auch in Tests läuft. Gebaut und entschieden in Rust (src-wasm/gamepadui.rs, Befehle gp_panel und gp_view);
 * antwortet Rust nicht, gibt es nur den Titel bzw. eine neutrale Anzeige (dann lässt sich das Gamepad nicht einschalten).
 * NUR ANZEIGE: ob gefahren werden darf (Totmann, Sperrgründe), entscheidet weiterhin gamepad.ts/gamepadLogic.ts –
 * diese Anzeige läuft nur, solange der Abschnitt offen ist, und nichts wartet auf sie.
 * tests/gamepadUiRust.test.ts
 */
import { rustNow, rustNowIfKnown } from "../wasm/rustNow.ts";
import { escapeHtml } from "../i18n/htmlEsc.ts";
import { SPEED_LEVELS, buttonLabel } from "../gamepadLogic.ts";

export type Tr = (key: string) => string;

// ---------------------------------------------------------------------------------------------------------------------
// Oberfläche

let keys: string[] | null = null;

export function gamepadPanelHtmlWith(tr: Tr): string {
  try {
    if (!keys) keys = rustNowIfKnown<{ keys: string[] }>("gp_panel", { keys: true })?.keys ?? null;
    if (keys) {
      const tx: Record<string, string> = {};
      for (const k of keys) tx[k] = tr(k);
      const r = rustNow<{ html: string }>("gp_panel", { tx });
      if (r && typeof r.html === "string" && r.html.includes('id="gp-deadman"')) return r.html;
    }
  } catch { /* unten */ }
  console.warn("gp_panel: keine Antwort von Rust");
  return `<div class="menu-section-unified" id="gp-section"><h3 class="menu-trigger">${escapeHtml(tr("gp.title"))}</h3></div>`;
}

// ---------------------------------------------------------------------------------------------------------------------
// Live-Anzeige

/** was die Anzeige braucht (aus GamepadView und den Einstellungen) */
export interface GpViewIn {
  v: null | { api: boolean; pad: null | { standard: boolean; axes: number[] }; reason: string | null; driving: boolean; level: number };
  enabled: boolean; deadman: number; maxFeed: number; maxFeedZ: number;
}
export interface GpViewOut {
  key: string; cls: string; b: string;
  speed: { p: number; f: number; z: number };
  live: boolean; nonStd: boolean;
  axes: [string, string][];   // je Achse: left, width (mit %)
}

const fin = (x: unknown) => typeof x === "number" && Number.isFinite(x);

export function gpView(i: GpViewIn): GpViewOut {
  // nur, was JSON trägt: Vorschub keine Zahl → 0, unbekannte Stufe → 1 (Achsen ohne Zahl macht JSON zu null = 0)
  const num = (x: unknown) => (fin(x) ? x as number : 0);
  const lv = i.v?.level;
  const j: GpViewIn = {
    ...i, deadman: num(i.deadman), maxFeed: num(i.maxFeed), maxFeedZ: num(i.maxFeedZ),
    v: i.v ? { ...i.v, level: Number.isInteger(lv) && lv! >= 0 && lv! < SPEED_LEVELS.length ? lv! : 1 } : null,
  };
  try {
    const r = rustNow<GpViewOut>("gp_view", j);
    if (r && typeof r.key === "string" && Array.isArray(r.axes)) return r;
  } catch { /* unten */ }
  return { key: "gp.st.noPad", cls: "gp-status", b: buttonLabel(j.deadman), speed: { p: 0, f: 0, z: 0 }, live: false, nonStd: false, axes: [] };
}
