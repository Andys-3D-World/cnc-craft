/**
 * RECHTES PANEL: BREITE (UND KONSOLEN-HÖHE) PER MAUS ÄNDERN
 *
 *   - Am linken Rand des rechten Panels (CAM und Simulation) sitzt ein schmaler Griff.
 *     Ziehen = Breite ändern, Doppelklick = zurück auf Standardbreite.
 *   - Die Breite wird pro Bereich gespeichert (localStorage) und beim nächsten Start wieder benutzt.
 *   - Technisch: Die Breite steht in der CSS-Variable --rp-w am Layout-Container
 *     (styles.css: grid-template-columns ... var(--rp-w, Standard)).
 *     Die Zeichenfläche passt sich über ihren ResizeObserver von selbst an.
 *   - Den Griff baut src-ui/resizew.rs.
 */
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";

/**
 * Griff an das Panel hängen.
 * @param layout  Grid-Container (.main-content bzw. .sim-layout)
 * @param panel   das rechte Panel darin
 * @param key     Name zum Speichern ("cam", "sim")
 */
export function attachPanelResizer(layout: HTMLElement | null, panel: HTMLElement | null, key: string) {
  // den Griff baut src-ui/resizew.rs
  void loadRustUi().then(ui => ui!.panel_resizer(layout, panel, key, () => t("panel.resizeTip")));
}

/**
 * KONSOLE: HÖHE PER MAUS ÄNDERN
 * Griff an der Oberkante der Konsole im rechten Panel. Ziehen = Höhe ändern,
 * Doppelklick = Standardhöhe. Die Höhe wird gespeichert (src-ui/resizew.rs).
 */
export function attachConsoleResizer(con: HTMLElement | null) {
  void loadRustUi().then(ui => ui!.console_resizer(con, () => t("panel.consoleResizeTip")));
}
