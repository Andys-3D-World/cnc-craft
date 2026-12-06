/**
 * GAMEPAD (Reiter "Maschine"): ein/aus, erkanntes Gamepad, Live-Anzeige, Belegung, Geschwindigkeit, Totzone
 * Die Steuerung selbst steht in gamepad.ts, die Regeln in gamepadLogic.ts.
 * Der Gamepad-Name kommt vom Gerät: nur über textContent ausgeben.
 */
import { t } from "../i18n/i18n";
import { GamepadView, gamepadConfig, setGamepadConfig, setGamepadListener, initGamepad } from "../gamepad";
import { GamepadAction, assignButton, buttonLabel } from "../gamepadLogic";
import { gamepadPanelHtmlWith, gpView } from "./gamepadUi";
import { jogNow, cfgOk } from "../jogRulesRust";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

/** Abschnitt im Reiter „Maschine“ – gebaut in Rust (gamepadUi.ts), sonst die bisherige Fassung */
export function gamepadPanelHtml(): string {
  return gamepadPanelHtmlWith(t);
}

/** Belegen: Rust prüft sofort (jogNow), eine Antwort mit Doppelbelegung o. Ä. gilt nicht – dann die bisherige Rechnung */
function assignChecked(target: GamepadAction | "deadman", btn: number) {
  const before = gamepadConfig();
  return jogNow(["assignButton", before, target, btn], () => assignButton(before, target, btn),
    r => cfgOk(r) && r.enabled === before.enabled && r.maxFeed === before.maxFeed && r.maxFeedZ === before.maxFeedZ);
}

/** Schalter „Rust“: die Oberfläche läuft in Rust (src-ui/gamepadw.rs); Lesen des Gamepads und Fahren bleiben in gamepad.ts */
export function initGamepadPanel(logFn: (s: string) => void) {
  if (!options.rust2d) { initGamepadPanelTs(logFn); return; }
  void loadRustUi().then(ui => {
    if (!ui?.gp_init) { initGamepadPanelTs(logFn); return; }
    initGamepad(logFn);
    ui.gp_init({ t, config: gamepadConfig, setConfig: setGamepadConfig, setListener: setGamepadListener, assign: assignChecked, buttonLabel, gpView });
  });
}

export function initGamepadPanelTs(logFn: (s: string) => void) {
  initGamepad(logFn);
  const $ = <E extends HTMLElement>(id: string) => document.getElementById(id) as E | null;
  const section = $("gp-section");
  if (!section) return;
  const enabled = $<HTMLInputElement>("gp-enabled")!, deadman = $<HTMLSelectElement>("gp-deadman")!;
  const maxFeed = $<HTMLInputElement>("gp-maxfeed")!, maxFeedZ = $<HTMLInputElement>("gp-maxfeedz")!, zone = $<HTMLInputElement>("gp-deadzone")!;
  const actionSelects = Array.from(section.querySelectorAll<HTMLSelectElement>("select[data-gp-action]"));

  const fill = () => {
    const c = gamepadConfig();
    enabled.checked = c.enabled;
    deadman.value = String(c.deadman);
    maxFeed.value = String(c.maxFeed);
    maxFeedZ.value = String(c.maxFeedZ);
    zone.value = String(Math.round(c.deadzone * 100));
    for (const s of actionSelects) s.value = String(c.buttons[s.dataset.gpAction as GamepadAction]);
  };
  fill();

  enabled.addEventListener("change", () => setGamepadConfig({ ...gamepadConfig(), enabled: enabled.checked }));
  // belegen: Rust rechnet sofort (WebAssembly), eine Antwort mit Doppelbelegung o. Ä. gilt nicht – dann das Fenster
  const assign = (target: GamepadAction | "deadman", btn: number) => {
    setGamepadConfig(assignChecked(target, btn));
    fill();
  };
  deadman.addEventListener("change", () => assign("deadman", parseInt(deadman.value, 10)));
  for (const s of actionSelects) {
    s.addEventListener("change", () => assign(s.dataset.gpAction as GamepadAction, parseInt(s.value, 10)));
  }
  const numbers = () => {
    setGamepadConfig({ ...gamepadConfig(), maxFeed: parseFloat(maxFeed.value), maxFeedZ: parseFloat(maxFeedZ.value), deadzone: parseFloat(zone.value) / 100 });
    fill();
  };
  for (const el of [maxFeed, maxFeedZ, zone]) el.addEventListener("change", numbers);

  // ---- Live-Anzeige (nur ändern, was sich geändert hat) ----
  const status = $("gp-status")!, nameEl = $("gp-name")!, live = $("gp-live")!, nonStd = $("gp-nonstd")!;
  const btnBox = $("gp-buttons")!, axesBox = $("gp-axes")!, speed = $("gp-speed")!;
  let leds: HTMLElement[] = [], fills: HTMLElement[] = [];

  const build = (nButtons: number, nAxes: number) => {
    btnBox.textContent = ""; axesBox.textContent = "";
    leds = []; fills = [];
    for (let i = 0; i < nButtons; i++) {
      const el = document.createElement("span");
      el.className = "gp-led";
      el.textContent = String(i);
      el.title = buttonLabel(i);
      btnBox.appendChild(el); leds.push(el);
    }
    for (let i = 0; i < nAxes; i++) {
      const row = document.createElement("div");
      row.className = "gp-axis";
      row.textContent = String(i);
      const bar = document.createElement("div");
      bar.className = "gp-axis-bar";
      const f = document.createElement("div");
      f.className = "gp-axis-fill";
      bar.appendChild(f); row.appendChild(bar);
      axesBox.appendChild(row); fills.push(f);
    }
  };
  const setText = (el: HTMLElement, s: string) => { if (el.textContent !== s) el.textContent = s; };

  const render = (v: GamepadView | null) => {
    const c = gamepadConfig();
    const pad = v?.pad ?? null;
    // was angezeigt wird, entscheidet Rust (gamepadUi.ts) – nur Anzeige, das Fahren selbst prüft gamepad.ts
    const g = gpView({ v, enabled: c.enabled, deadman: c.deadman, maxFeed: c.maxFeed, maxFeedZ: c.maxFeedZ });
    setText(status, t(g.key, { b: g.b }));
    if (status.className !== g.cls) status.className = g.cls;

    setText(nameEl, pad ? pad.id : "");
    live.style.display = g.live ? "" : "none";
    nonStd.style.display = g.nonStd ? "" : "none";
    setText(speed, t("gp.speed", g.speed));
    if (!pad) return;
    if (leds.length !== pad.buttons.length || fills.length !== pad.axes.length) build(pad.buttons.length, pad.axes.length);
    pad.buttons.forEach((b, i) => leds[i].classList.toggle("gp-on", b));
    g.axes.forEach(([left, width], i) => {
      fills[i].style.left = left;
      fills[i].style.width = width;
    });
  };
  setGamepadListener(render, () => !section.classList.contains("collapsed") && section.getClientRects().length > 0);
  render(null);
  window.addEventListener("cnc-language-changed", () => render(null));
}
