/**
 * RECHTE SEITE: Job-Leiste (immer sichtbar), drei Reiter, Konsole (unten, zu Beginn zugeklappt)
 *
 *   Job-Leiste – Zustand, Fortschritt, „Zur Maschine“, Start/Pause/Stopp: egal, welcher Reiter offen ist
 *   Objekt     – Lage/Größe der Auswahl, Werkzeug, Bahn-Korrektur, Frästiefe; Selteneres unter „Erweitert“
 *   Auftrag    – Simulation, G-Code speichern/laden, Werkzeuge im Auftrag, alles was für alle Formen gilt, Nullpunkt, Arbeitsraum
 *   Maschine   – Position (bleibt oben stehen), Verbindung, manuelle Fahrt, Maschine (Entsperren, Referenzfahrt …),
 *                Spindel/Laser/Brenner mit Overrides (spindlePanel.ts), Antasten, Makros …
 *   Jeder Reiter hat Unter-Reiter (src-ui/rpsub.rs), damit nicht alles auf einmal zu sehen ist.
 *   Objekt ohne Auswahl: nur Ebenen + Hinweis (Abschnitte .needs-sel sind dann versteckt)
 */
import { FLUTE_DEFAULT } from "../fluting";
import { TRO_DEFAULT, TRO_STEP_MAX, TRO_STEP_MIN, TRO_W_MAX, TRO_W_MIN } from "../trochoid";
import { icon } from "./icons";
import { t } from "../i18n/i18n";
import { toolPickerHtml, toolSummaryHtml } from "./toolPicker";
import { millProfilePickerHtml } from "./millProfilePicker";
import { opsPanelHtml } from "./opsPanel";
import { modeSwitchHtml, laserLayersHtml, laserSettingsHtml } from "./laserPanel";
import { rotarySectionHtml } from "./rotaryPanel";
import { plasmaCutsHtml, plasmaSettingsHtml } from "./plasmaPanel";
import { plotterPenHtml, plotterSettingsHtml } from "./plotterPanel";
import { lathePanelHtml, latheZeroHtml } from "./lathePanel";
import { stockSectionHtml } from "./stockPanel";
import { placesSectionHtml } from "./placesPanel";
import { twoSidedSectionHtml } from "./twoSidedPanel";
import { machineLineHtml } from "./machineWizard";
import { spindlePanelHtml } from "./spindlePanel";
import { probePanelHtml } from "./probePanel";
import { pinLedsHtml } from "./pinLeds";
import { workshopPanelHtml } from "./workshopPanel";
import { gamepadPanelHtml } from "./gamepadPanel";
import { wcsRowHtml } from "./wcsPanel";
import { macroPanelHtml } from "./macroPanel";
import { vfdPanelHtml } from "./vfdPanel";
import { setSectionOpen } from "../ui";
import { feedAdapt, loadFeedAdapt } from "../feedAdapt";
import { arcFit, loadArcFit } from "../arcFit";
import { SKIN_DEFAULT, SKIN_MIN, SKIN_MAX, SKIN_FEED_MIN } from "../onionSkin";
import { postRowsHtml, initPostPanel } from "./postPanel";
import { rightPanelHtml } from "./rightPanelHtml";
import { loadRustUi } from "../rustUi";

export function renderRightPanel(container: HTMLElement) {
  container.innerHTML = rightPanelHtml(t, {
    modeSwitch: modeSwitchHtml(),
    laserLayers: laserLayersHtml(),
    plasmaCuts: plasmaCutsHtml(),
    lathePanel: lathePanelHtml(),
    plotterPen: plotterPenHtml(),
    toolPicker: toolPickerHtml(),
    opsPanel: opsPanelHtml(),
    millProfilePicker: millProfilePickerHtml(),
    troW: String(TRO_DEFAULT.w),
    troWMin: String(TRO_W_MIN),
    troWMax: String(TRO_W_MAX),
    troStep: String(TRO_DEFAULT.step),
    troStepMin: String(TRO_STEP_MIN),
    troStepMax: String(TRO_STEP_MAX),
    fluteIn: String(FLUTE_DEFAULT.in),
    fluteStart: String(FLUTE_DEFAULT.start),
    fluteOut: String(FLUTE_DEFAULT.out),
    fluteEnd: String(FLUTE_DEFAULT.end),
    skinDefault: String(SKIN_DEFAULT),
    skinMin: String(SKIN_MIN),
    skinMax: String(SKIN_MAX),
    skinFeedMin: String(SKIN_FEED_MIN),
    plotterSettings: plotterSettingsHtml(),
    postRows: postRowsHtml(),
    toolSummary: toolSummaryHtml(),
    stockSection: stockSectionHtml(),
    placesSection: placesSectionHtml(),
    twoSidedSection: twoSidedSectionHtml(),
    laserSettings: laserSettingsHtml(),
    rotarySection: rotarySectionHtml(),
    plasmaSettings: plasmaSettingsHtml(),
    machineLine: machineLineHtml(),
    pinLeds: pinLedsHtml(),
    wcsRow: wcsRowHtml(),
    latheZero: latheZeroHtml(),
    iconJobHere: icon("jobHere", 14),
    macroPanel: macroPanelHtml(),
    spindlePanel: spindlePanelHtml(),
    vfdPanel: vfdPanelHtml(),
    probePanel: probePanelHtml(),
    workshopPanel: workshopPanelHtml(),
    gamepadPanel: gamepadPanelHtml(),
    iconConsole: icon("console", 15),
  });

  // Vorschub in Kurven anpassen (gemerkt, gilt für alle Formen)
  loadFeedAdapt();
  loadArcFit();

  // Post-Prozessor für die gespeicherte Datei (nur Fräse)
  initPostPanel(container);

  // die Verdrahtung (Reiter, Konsole, Bogen/Vorschub, „Erweitert“) macht src-ui/rpwire.rs
  const host = { arcFit, feedAdapt, sectionOpen: (k: string, o: boolean) => setSectionOpen(k, o), t: (k: string) => t(k) };
  void loadRustUi().then(ui => ui!.right_panel_wire(container, host));
}
