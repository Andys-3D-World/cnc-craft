/**
 * DEMO-FAHREN ohne Maschine: nur die angezeigte Position ändert sich, gesendet wird nichts.
 * Prüfen (Bett, Z-Grenzen), Meldungen und Anzeige sind in Rust (src-ui/connw.rs, demo_jog); der Maschinen-Reiter ruft
 * das dort direkt. Diese Hülle bleibt für andere Aufrufer.
 */
import { liveMachinePos } from "./render";
import { t } from "./i18n/i18n";
import { fmtLen } from "./units";
import { rustUiNow } from "./rustUi";

export function handleJogClick(
  btn: HTMLElement,
  getDistance: () => number,
  getFeedrate: () => number,
  isHomed: boolean,
  appendToConsole: (t: string) => void,
  triggerRedraw: () => void
) {
  if (!isHomed) {
    appendToConsole(t("jog.homeFirst"));
    return;
  }
  rustUiNow()?.demo_jog({ t, log: appendToConsole, liveMachinePos, fmtLen }, btn, getDistance, getFeedrate, triggerRedraw);
}
