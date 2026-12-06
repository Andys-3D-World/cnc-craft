/**
 * GAMEPAD (Reiter "Maschine"): ein/aus, erkanntes Gamepad, Live-Anzeige, Belegung, Geschwindigkeit, Totzone
 * Die Steuerung selbst steht in gamepad.ts, die Regeln in gamepadLogic.ts.
 * Der Gamepad-Name kommt vom Gerät: nur über textContent ausgeben.
 */
import { t } from "../i18n/i18n";
import { gamepadConfig, setGamepadConfig, setGamepadListener, initGamepad } from "../gamepad";
import { GamepadAction, assignButton, buttonLabel } from "../gamepadLogic";
import { gamepadPanelHtmlWith, gpView } from "./gamepadUi";
import { jogNow, cfgOk } from "../jogRulesRust";
import { loadRustUi } from "../rustUi";

/** Abschnitt im Reiter „Maschine“ – gebaut in Rust (gamepadUi.ts) */
export function gamepadPanelHtml(): string {
  return gamepadPanelHtmlWith(t);
}

/** Belegen: Rust prüft sofort (jogNow), eine Antwort mit Doppelbelegung o. Ä. gilt nicht – dann die Rechnung in TypeScript */
function assignChecked(target: GamepadAction | "deadman", btn: number) {
  const before = gamepadConfig();
  return jogNow(["assignButton", before, target, btn], () => assignButton(before, target, btn),
    r => cfgOk(r) && r.enabled === before.enabled && r.maxFeed === before.maxFeed && r.maxFeedZ === before.maxFeedZ);
}

/** Die Oberfläche läuft in Rust (src-ui/gamepadw.rs); Lesen des Gamepads und Fahren bleiben in gamepad.ts */
export function initGamepadPanel(logFn: (s: string) => void) {
  void loadRustUi().then(ui => {
    initGamepad(logFn);
    ui!.gp_init({ t, config: gamepadConfig, setConfig: setGamepadConfig, setListener: setGamepadListener, assign: assignChecked, buttonLabel, gpView });
  });
}
