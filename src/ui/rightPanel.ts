/**
 * RECHTE SEITE: Job-Leiste (immer sichtbar), drei Reiter, Konsole (unten, zu Beginn zugeklappt)
 *
 *   Job-Leiste – Zustand, Fortschritt, „Zur Maschine“, Start/Pause/Stopp: egal, welcher Reiter offen ist
 *   Objekt     – Lage/Größe der Auswahl, Werkzeug, Bahn-Korrektur, Frästiefe; Selteneres unter „Erweitert“
 *   Auftrag    – Simulation, G-Code speichern/laden, Werkzeuge im Auftrag, alles was für alle Formen gilt, Nullpunkt, Arbeitsraum
 *   Maschine   – Position, Verbindung (klappt nach dem Verbinden zu), manuelle Fahrt, Maschine (Entsperren, Referenzfahrt …),
 *                Spindel/Laser/Brenner mit Overrides (spindlePanel.ts), Antasten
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
import { MACHINE_EVENT } from "../machine";
import { feedAdapt, loadFeedAdapt, saveFeedAdapt, clampPct } from "../feedAdapt";
import { arcFit, loadArcFit, saveArcFit, clampArcTol } from "../arcFit";
import { SKIN_DEFAULT, SKIN_MIN, SKIN_MAX, SKIN_FEED_MIN } from "../onionSkin";
import { postRowsHtml, initPostPanel } from "./postPanel";
import { rightPanelHtml } from "./rightPanelHtml";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

const CONSOLE_KEY = "cnc_craft_console_collapsed";
const ADV_KEY = "cnc_craft_mill_advanced";
/** Meldungen, bei denen die zugeklappte Konsole von selbst aufgeht (alle Sprachen) */
const ERROR_RE = /error|fehler|erreur|errore|fout|błąd|alarm|⚠|❌|⛔/i;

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

  // Schalter „Rust“: die Verdrahtung macht src-ui/rpwire.rs (gleiches Verhalten); ohne Rust-Teil wie bisher
  if (options.rust2d) {
    const host = { arcFit, feedAdapt, sectionOpen: (k: string, o: boolean) => setSectionOpen(k, o), t: (k: string) => t(k) };
    void loadRustUi().then(ui => ui?.right_panel_wire ? ui.right_panel_wire(container, host) : wireRightPanelTs(container));
    return;
  }
  wireRightPanelTs(container);
}

function wireRightPanelTs(container: HTMLElement) {
  const afOn = container.querySelector<HTMLInputElement>("#arc-fit-on")!, afTol = container.querySelector<HTMLInputElement>("#arc-fit-tol")!;
  const afShow = () => { afOn.checked = arcFit.on; afTol.value = String(arcFit.tol); afTol.disabled = !arcFit.on; };
  afShow();
  afOn.addEventListener("change", () => { arcFit.on = afOn.checked; saveArcFit(); afShow(); });
  afTol.addEventListener("change", () => { const v = parseFloat(afTol.value); if (Number.isFinite(v) && v > 0) arcFit.tol = clampArcTol(v); saveArcFit(); afShow(); });
  const faOn = container.querySelector<HTMLInputElement>("#feed-adapt-on")!, faMin = container.querySelector<HTMLInputElement>("#feed-adapt-min")!;
  const faShow = () => { faOn.checked = feedAdapt.on; faMin.value = String(feedAdapt.minPct); faMin.disabled = !feedAdapt.on; };
  faShow();
  faOn.addEventListener("change", () => { feedAdapt.on = faOn.checked; saveFeedAdapt(); faShow(); });
  faMin.addEventListener("change", () => { const v = parseFloat(faMin.value); if (Number.isFinite(v)) feedAdapt.minPct = clampPct(v); saveFeedAdapt(); faShow(); });

  // „Erweitert“ offen oder zu: gemerkt
  const adv = container.querySelector<HTMLDetailsElement>("#rp-adv-mill")!;
  try { adv.open = localStorage.getItem(ADV_KEY) === "1"; } catch { /* egal */ }
  adv.addEventListener("toggle", () => { try { localStorage.setItem(ADV_KEY, adv.open ? "1" : "0"); } catch { /* egal */ } });

  // Reiter umschalten
  const tabs = container.querySelectorAll<HTMLButtonElement>(".rp-tab");
  tabs.forEach(t => t.addEventListener("click", () => {
    tabs.forEach(x => x.classList.toggle("active", x === t));
    container.querySelectorAll(".rp-page").forEach(p => p.classList.toggle("active", p.id === t.dataset.rp));
  }));

  // Konsole ein-/ausklappen (gemerkt). Zugeklappt: Zähler für neue Meldungen, bei Fehlern/Alarm geht sie von selbst auf
  const con = container.querySelector<HTMLElement>("#rp-console")!;
  const badge = container.querySelector<HTMLElement>("#rp-console-new")!;
  let unseen = 0;
  const setCollapsed = (c: boolean) => {
    con.classList.toggle("collapsed", c);
    if (!c) { unseen = 0; badge.textContent = ""; }
    try { localStorage.setItem(CONSOLE_KEY, c ? "1" : "0"); } catch { /* egal */ }
  };
  // Zu Beginn zugeklappt: die letzte Meldung steht in der Kopfzeile, bei Fehlern geht sie von selbst auf
  let startCollapsed = true;
  try { startCollapsed = localStorage.getItem(CONSOLE_KEY) !== "0"; } catch { /* egal */ }
  con.classList.toggle("collapsed", startCollapsed);
  container.querySelector("#rp-console-toggle")!.addEventListener("click", () => setCollapsed(!con.classList.contains("collapsed")));
  const log = container.querySelector("#console-log");
  const lastLine = container.querySelector<HTMLElement>("#rp-console-last")!;
  lastLine.textContent = t("rp.ready");
  if (log) new MutationObserver(recs => {
    const added = recs.flatMap(r => [...r.addedNodes]).map(n => n.textContent || "");
    if (!added.length) return;
    const text = added.join("\n").split("\n").map(l => l.trim()).filter(Boolean).pop();
    if (text) lastLine.textContent = text; // nur als Text: Meldungen können Antworten vom Board enthalten
    if (!con.classList.contains("collapsed")) return;
    if (added.some(x => ERROR_RE.test(x))) { setCollapsed(false); log.scrollTop = log.scrollHeight; return; }
    unseen += added.length;
    badge.textContent = String(Math.min(unseen, 99)) + (unseen > 99 ? "+" : "");
  }).observe(log, { childList: true });

  // Verbindung: nach dem Verbinden zuklappen, nach dem Trennen wieder aufklappen (nicht gemerkt)
  window.addEventListener(MACHINE_EVENT, e => {
    const ty = (e as CustomEvent).detail?.type;
    if (ty === "connected") setSectionOpen("rp.connection", false);
    else if (ty === "disconnected") setSectionOpen("rp.connection", true);
  });

  // Aktiv-Markierung für die Bahn-Korrektur-Knöpfe
  ["part", "hole", "engrave", "pocket", "vcarve", "drill", "face"].forEach(mode => {
    const btn = container.querySelector(`#cam-mode-${mode}`);
    btn?.addEventListener("click", () => {
      container.querySelectorAll("#cam-mode-part, #cam-mode-hole, #cam-mode-engrave, #cam-mode-pocket, #cam-mode-vcarve, #cam-mode-drill, #cam-mode-face")
        .forEach(b => b.classList.remove("cam-mode-active"));
      btn.classList.add("cam-mode-active");
    });
  });
}
