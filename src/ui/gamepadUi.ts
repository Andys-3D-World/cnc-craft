/**
 * GAMEPAD-ABSCHNITT (Reiter „Maschine“): Oberfläche und Live-Anzeige ohne Fenster – für ui/gamepadPanel.ts, damit es
 * auch in Tests läuft. Gebaut und entschieden in Rust (src-wasm/gamepadui.rs, Befehle gp_panel und gp_view);
 * die *Ts-Fassungen sind die bisherigen und springen ein, wenn Rust nicht antwortet.
 * NUR ANZEIGE: ob gefahren werden darf (Totmann, Sperrgründe), entscheidet weiterhin gamepad.ts/gamepadLogic.ts –
 * diese Anzeige läuft nur, solange der Abschnitt offen ist, und nichts wartet auf sie.
 * tests/gamepadUiRust.test.ts
 */
import { rustNow, rustNowIfKnown } from "../wasm/rustNow.ts";
import { escapeAttr, escapeHtml } from "../i18n/htmlEsc.ts";
import { ACTIONS, BUTTON_COUNT, SPEED_LEVELS, buttonLabel, type GamepadAction } from "../gamepadLogic.ts";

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
  } catch { /* bisherige Fassung */ }
  return gamepadPanelHtmlTs(tr);
}

export function gamepadPanelHtmlTs(tr: Tr): string {
  const T = (key: string) => `<span data-i18n="${key}">${escapeHtml(tr(key))}</span>`;
  const tip = (key: string) => `data-i18n-tip="${key}" data-tip="${escapeAttr(tr(key))}"`;
  const options = (withNone: boolean) => {
    let s = withNone ? `<option value="-1">—</option>` : "";
    for (let i = 0; i < BUTTON_COUNT; i++) s += `<option value="${i}">${buttonLabel(i)}</option>`;
    return s;
  };
  const row = (a: GamepadAction) =>
    `<label class="prop-row">${T("gp.act." + a)}<select class="gp-select" data-gp-action="${a}">${options(true)}</select></label>`;
  return `
    <div class="menu-section-unified" id="gp-section">
      <h3 class="menu-trigger">${T("gp.title")}</h3>
      <div class="menu-body rp-box">
        <div class="tool-scope">${T("gp.intro")}</div>
        <label class="prop-row" style="cursor:pointer;">${T("gp.enable")}<input type="checkbox" id="gp-enabled" style="width:auto;"></label>
        <div id="gp-status" class="gp-status"></div>
        <div id="gp-name" class="tool-scope"></div>
        <div id="gp-live" style="display:none;">
          <div id="gp-buttons" class="gp-buttons"></div>
          <div id="gp-axes" class="gp-axes" style="margin-top:4px;"></div>
        </div>
        <div id="gp-nonstd" class="tool-scope" style="display:none;">${T("gp.nonStandard")}</div>

        <div class="gp-head">${T("gp.moveHead")}</div>
        <label class="prop-row" ${tip("gp.deadmanTip")}>${T("gp.deadman")}<select class="gp-select" id="gp-deadman">${options(false)}</select></label>
        <label class="prop-row" ${tip("gp.maxFeedTip")}>${T("gp.maxFeed")}<input type="number" id="gp-maxfeed" class="prop-input" min="10" step="100"></label>
        <label class="prop-row" ${tip("gp.maxFeedZTip")}>${T("gp.maxFeedZ")}<input type="number" id="gp-maxfeedz" class="prop-input" min="10" step="50"></label>
        <label class="prop-row" ${tip("gp.deadzoneTip")}>${T("gp.deadzone")}<input type="number" id="gp-deadzone" class="prop-input" min="5" max="50" step="1"></label>
        <div id="gp-speed" class="tool-scope"></div>

        <div class="gp-head">${T("gp.buttonsHead")}</div>
        ${ACTIONS.map(row).join("")}
        <div class="tool-scope">${T("gp.safety")}</div>
      </div>
    </div>`;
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
  // nur, was JSON unverändert trägt (keine NaN/Unendlich, gültige Stufe) – sonst gleich die bisherige Rechnung
  const lv = i.v?.level ?? 1;
  if (fin(i.deadman) && fin(i.maxFeed) && fin(i.maxFeedZ) && Number.isInteger(lv) && lv >= 0 && lv < SPEED_LEVELS.length) {
    try {
      const r = rustNow<GpViewOut>("gp_view", i);
      if (r && typeof r.key === "string" && Array.isArray(r.axes)) return r;
    } catch { /* bisherige Fassung */ }
  }
  return gpViewTs(i);
}

export function gpViewTs(i: GpViewIn): GpViewOut {
  const v = i.v;
  const pad = v?.pad ?? null;
  let key: string, cls = "gp-status";
  if (v && !v.api) key = "gp.st.noApi";
  else if (!pad) key = "gp.st.noPad";
  else if (!i.enabled) key = "gp.st.off";
  else if (v?.reason) key = "gp.why." + v.reason;
  else if (v?.driving) { key = "gp.st.driving"; cls += " gp-driving"; }
  else { key = "gp.st.ready"; cls += " gp-ready"; }
  const lv = v?.level ?? 1;
  return {
    key, cls, b: buttonLabel(i.deadman),
    speed: { p: SPEED_LEVELS[lv] * 100, f: Math.round(SPEED_LEVELS[lv] * i.maxFeed), z: Math.round(SPEED_LEVELS[lv] * i.maxFeedZ) },
    live: !!pad, nonStd: !!pad && !pad.standard,
    axes: (pad?.axes ?? []).map(a => {
      const x = Math.max(-1, Math.min(1, Number.isFinite(a) ? a : 0)) * 50;
      return [(x < 0 ? 50 + x : 50) + "%", Math.abs(x) + "%"] as [string, string];
    }),
  };
}
