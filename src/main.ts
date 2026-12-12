import { canvasColors, initThemeButton } from "./theme";
import { initConnection } from "./connection";
import { initMachine } from "./machine";
import { initStreamEvents } from "./machineStream";
import { initSettingsPage } from "./ui/settingsPage";
import { initFlashPage } from "./ui/flashPage";
import { exportGcodeToFile, generateGcodeFull } from "./cam";
import { initSimulation, setSimProgram } from "./sim/simulation";
import { openCostDialog } from "./ui/costCalc";
import { initOpsPanel, refreshOps } from "./ui/opsPanel";
import { streamState } from "./machineStream";
import { rust2dDraw, rust2dHide, rust2dOverlayCtx, rust2dOverlayDraw } from "./view2dRust";
import { bedSizeMm } from "./editor/editorState";
import { initCollapsibleMenus } from "./ui";
import { initLightBurnTooltips } from "./tooltips";
import { renderCamPanel, renderEditorToolbar } from "./ui/camPanel";
import { initFlyouts } from "./ui/flyout";
import { initEmojiIcons } from "./ui/emojiIcons";
import { renderRightPanel } from "./ui/rightPanel";
import { initToolLibrary } from "./toolLibrary";
import { initToolPicker, refreshToolPicker } from "./ui/toolPicker";
import { initMillProfilePicker, refreshMillProfilePicker } from "./ui/millProfilePicker";
import { initMachineMode, isLathe, isPlasma } from "./machineMode";
import { rotary } from "./rotary";
import { isPrism } from "./rotaryStock";
import { initRotaryPanel } from "./ui/rotaryPanel";
import { initLaserLayers } from "./laserLayers";
import { initLaserPanel, refreshLaserPanel } from "./ui/laserPanel";
import { initPlasmaCuts } from "./plasmaCuts";
import { initLathePanel } from "./ui/lathePanel";
import { openLatheDialog } from "./ui/latheDialog";
import { initLathe } from "./lathe/latheJob";
import { initPlasmaPanel, refreshPlasmaPanel } from "./ui/plasmaPanel";
import { initPlotterPanel, refreshPlotterPanel, drawPlotterPreview } from "./ui/plotterPanel";
import { sendState, stopSend } from "./plotterSend";
import { initPlotter } from "./plotterJob";
import { initStock } from "./stock";
import { initStockPanel } from "./ui/stockPanel";
import { initPlacesPanel } from "./ui/placesPanel";
import { initDrawingZero } from "./drawingZero";
import { design3dOn, initDesign3d, paintDesign3d } from "./editor/design3d";
import { applySavedMachine, initMachineWizard, welcomeOnFirstStart } from "./ui/machineWizard";
import { initJobTools } from "./ui/jobTools";
import { loadRustUi } from "./rustUi";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { initSpindlePanel } from "./ui/spindlePanel";
import { initProbePanel } from "./ui/probePanel";
import { initWorkshopPanel } from "./ui/workshopPanel";
import { initVfdPanel } from "./ui/vfdPanel";
import { initGamepadPanel } from "./ui/gamepadPanel";
import { initWcsPanel } from "./ui/wcsPanel";
import { initMacroPanel } from "./ui/macroPanel";
import { initPinLeds } from "./ui/pinLeds";
import { initWiringPage } from "./ui/wiringPage";
import { initAboutDialog } from "./ui/aboutDialog";
import { initSupport } from "./ui/supportTip";
import { attachPanelResizer, attachConsoleResizer } from "./ui/panelResize";
import { initUpdater } from "./update/updater";
import { initProjectSafety } from "./projectSafety";
import { setupUiInputs } from "./uiInputs";
import { initTabsEngine } from "./tabsEngine";
import { buildJob, designLabel, okToBuild, okToStart, splitOk } from "./jobFlow";
import { stopPlanFor, holdSettled } from "./stopPlan";
import { checkNow } from "./ruleCheckRust";
import { abortProbe, probeRunning } from "./probe";
import { tcAbort, toolChangeBusy } from "./toolChange";
import { initHoldJog, holdJogStop } from "./holdJog";
import { macroRunning, cancelMacro } from "./macroRun";
import { machine, realtime, RT, jobStop, connectedMode } from "./machine";
import { initCommandPalette } from "./ui/commandPalette";
import { setupToolsHandler } from "./toolsHandler";
import { initMouseEngine } from "./mouseEngine";
import { bindOffsetModes } from "./offsetModes";
import { loadGcodeFromFile, loadGcodeFromText, startStreaming, pauseStreaming, stopStreaming, cardJob, checkJob } from "./machineStream";
import { noteStop as noteStopPressed } from "./stopSignal";
import { loadRustNow } from "./wasm/rustNow";
import { openResumeDialog } from "./ui/resumeDialog";
import { drawOverlay } from "./editor/overlay";
import { initHistory } from "./editor/history";
import { setEngraveLog } from "./raster/engraveDialog";
import { initMaterialView } from "./materialView";
import { solveConstraints } from "./editor/dims";
import { initBeds, refreshBeds, relabelBeds, gcodeFileName, setBedGuards } from "./editor/beds";
import { initTwoSidedPanel, refreshTwoSided, drawTwoSided } from "./ui/twoSidedPanel";
import { initSplitPanel, drawSplit } from "./ui/splitPanel";
import { drawReimport } from "./ui/reimportPanel";
import { initCommands, zoomFit } from "./editor/commands";
import { setTextRedraw } from "./editor/textTool";
import { initImports, importBytes } from "./importers/importManager";
import { initLanguageMenu } from "./ui/languageMenu";
import { renderToolTable, initToolPage } from "./ui/toolEditor";
import { initLibraryTab } from "./ui/libraryTab";
import { initLibSync } from "./libSync";
import { initCamera } from "./camera/camera";
import { restoreSettings, startSettingsMirror } from "./settingsStore";
import type { ToolName } from "./editor/editorState";
import { t, keysWithPrefix, initI18n, applyTranslations } from "./i18n/i18n";
import { initUnits, initUnitButton } from "./unitSetting";
import { fmtLenShort, unitName } from "./units";

export const state = {
  shapes: [] as any[],
  selectedShapeIds: [] as string[],
  currentTool: "select" as ToolName,
  scale: 1.0,
  offsetX: 40,
  offsetY: 40,
  isDeviceConnected: false
};

(window as any).cncState = state;

// Schreibt Meldungen in die Konsole rechts unten (und in die Entwickler-Konsole).
// Damit sie bei langen Jobs nicht immer langsamer wird:
//  - höchstens CONSOLE_MAX Zeilen, die ältesten fliegen raus (jede Zeile kostete sonst bei 40 000 Zeilen ~30 ms)
//  - Meldungen werden gesammelt und einmal pro Bild eingefügt (statt Layout + Scrollen je Zeile)
//  - gleiche Meldung direkt hintereinander wird nur gezählt: „… (×25)“
//  - nach unten scrollen nur, wenn man schon unten war (sonst springt es beim Zurücklesen weg)
const CONSOLE_MAX = 1000;
let consoleQueue: string[] = [];
let consoleFlush = 0;
let lastLine: { el: HTMLElement; text: string; n: number } | null = null;

function flushConsole() {
  cancelAnimationFrame(consoleFlush);
  consoleFlush = 0;
  const consoleEl = document.getElementById("console-log");
  const lines = consoleQueue;
  consoleQueue = [];
  if (!consoleEl || !lines.length) return;
  const atBottom = consoleEl.scrollHeight - consoleEl.scrollTop - consoleEl.clientHeight < 40;
  const frag = document.createDocumentFragment();
  let added = 0;
  for (const zeile of lines.slice(-CONSOLE_MAX)) {
    if (lastLine && lastLine.text === zeile && (lastLine.el.isConnected || lastLine.el.parentNode === frag)) {
      lastLine.n++;
      lastLine.el.textContent = `${zeile} (×${lastLine.n})`;
      continue;
    }
    const el = document.createElement("p");
    el.className = zeile.startsWith("⛔") ? "error-msg" : "system-msg";
    el.textContent = zeile;
    frag.appendChild(el);
    lastLine = { el, text: zeile, n: 1 };
    added++;
  }
  if (added) consoleEl.appendChild(frag);
  let extra = consoleEl.childElementCount - CONSOLE_MAX;
  while (extra-- > 0 && consoleEl.firstElementChild) consoleEl.firstElementChild.remove();
  if (atBottom) consoleEl.scrollTop = consoleEl.scrollHeight;
}

function appendToConsole(text: string) {
  // ohne „...“: bei sehr langen Texten würde das den Aufrufstapel sprengen
  for (const zeile of text.split("\n")) consoleQueue.push(zeile);
  if (consoleQueue.length > 4 * CONSOLE_MAX) consoleQueue = consoleQueue.slice(-CONSOLE_MAX);
  // einmal pro Bild einfügen; falls das Fenster gerade nicht zeichnet (verdeckt), spätestens nach 200 ms
  if (!consoleFlush) {
    consoleFlush = requestAnimationFrame(flushConsole);
    setTimeout(() => { if (consoleQueue.length) flushConsole(); }, 200);
  }
  console.log(text);
}

/** Rust (WebAssembly) fehlt: deutlich sagen, statt still falsch zu rechnen (nur eigener, übersetzter Text) */
function showRustMissing(key = "rust.missing") {
  const d = document.createElement("div");
  d.id = key === "rust.missing" ? "rust-missing" : "rust-ui-missing";
  d.setAttribute("role", "alert");
  d.style.cssText = "position:fixed;left:0;right:0;top:0;z-index:99999;padding:10px 14px;background:#b3261e;color:#fff;font-weight:600";
  d.textContent = "⚠ " + t(key);
  if (key === "rust.missing") {
    // ohne Rust wird die Oberfläche nicht gebaut – ein Stopp muss trotzdem da sein (z. B. neu geladen, während ein Job
    // läuft): Job abbrechen (bremst und setzt selbst zurück); läuft keiner, bremsen und danach zurücksetzen
    const b = document.createElement("button");
    b.textContent = "⏹ " + t("rp.stop");
    b.style.cssText = "margin-left:14px;padding:6px 18px;font-weight:700;cursor:pointer";
    b.addEventListener("click", () => {
      jobStop().catch(async () => {
        await realtime(RT.hold);
        await new Promise(r => setTimeout(r, 2500));
        await realtime(RT.reset);
      }).catch(e => console.error(e));
    });
    d.appendChild(b);
  }
  document.body.appendChild(d);
}

window.addEventListener("DOMContentLoaded", async () => {
  // Zuerst: Einstellungen aus der Datei im App-Datenordner zurückholen, falls sie im Speicher
  // der Oberfläche fehlen (z. B. nach einem Update) – danach jede Änderung in die Datei spiegeln
  const restored = await restoreSettings();
  startSettingsMirror();
  initI18n();
  // Rechen-Module als WebAssembly (wasm/rustNow.ts): ohne sie gibt es weder Rechnung noch Bedienfelder – erst laden, dann weiter
  if (!await loadRustNow()) { showRustMissing(); return; }
  // Oberfläche in Rust (src-ui): Fenster und Bedienfelder gibt es nur noch dort – erst laden, dann die Oberfläche bauen
  if (!await loadRustUi()) showRustMissing("rust.uiMissing");
  initLathe();         // Drehbank: gespeicherte Einstellungen und Werkzeuge (Rust räumt sie auf)
  initPlotter();       // Plotter: gespeicherte Einstellungen
  initUnits();         // mm oder Zoll (nur Anzeige und Eingabe – innen bleibt alles mm)
  initMachineMode();   // Fräse oder Laser (setzt die CSS-Klasse am <body>)
  initLaserLayers();
  initPlasmaCuts();
  initStock();
  const camContainer = document.getElementById("dynamic-cam-panel");
  const rightContainer = document.getElementById("dynamic-right-panel");
  const toolbarContainer = document.getElementById("editor-toolbar");
  if (camContainer) renderCamPanel(camContainer);
  if (toolbarContainer) renderEditorToolbar(toolbarContainer);
  initFlyouts();
  initEmojiIcons();
  if (rightContainer) renderRightPanel(rightContainer);
  applySavedMachine(); // gewählte Maschine: Bettgröße, Baudrate, Nullpunkt
  applyTranslations(document); // feste Texte aus index.html übersetzen

  setTimeout(() => {
    const canvas = document.getElementById("cnc-canvas") as HTMLCanvasElement;
    const ctx = canvas.getContext("2d");
    const clearBtn = document.getElementById("btn-clear-canvas");
    const saveGcodeBtn = document.getElementById("btn-save-gcode");
    const loadGcodeBtn = document.getElementById("btn-load-gcode");
    const jobStartBtn = document.getElementById("btn-job-start");
    const jobPauseBtn = document.getElementById("btn-job-pause");
    const jobStopBtn = document.getElementById("btn-job-stop");
    const bedWInput = document.getElementById("bed-w") as HTMLInputElement;
    const bedHInput = document.getElementById("bed-h") as HTMLInputElement;
    const bedInfo = document.getElementById("canvas-bed-info");

    // Neu zeichnen nur, wenn sich etwas geändert hat (spart Rechenleistung)
    let dirty = true;
    // Nur dann ein Bild anfordern, wenn etwas zu zeichnen ist: Im Leerlauf bleibt der Rechner so wirklich ruhig
    let paintQueued = false;
    const redraw = () => { dirty = true; if (!paintQueued) { paintQueued = true; requestAnimationFrame(paint); } };
    const paint = () => {
      paintQueued = false;
      if (dirty && ctx && canvas) {
        dirty = false;
        solveConstraints(); // Maße: abhängige Formen folgen ihrer Bezugsform
        if (design3dOn()) { rust2dHide(); paintDesign3d(ctx, canvas); } // Entwurf in 3D: dieselbe Zeichnung, schräg betrachtet
        else {
        // Rust zeichnet alles über die Grafikkarte (view2dRust.ts); die Fläche des Fensters bleibt darüber durchsichtig
        const bed = bedSizeMm();
        const rust = rust2dDraw(canvas, state.shapes, state.selectedShapeIds, state.offsetX, state.offsetY, state.scale, bed.w, bed.h);
        if (rust) ctx.clearRect(0, 0, canvas.width, canvas.height);
        else { rust2dHide(); ctx.fillStyle = canvasColors().bg; ctx.fillRect(0, 0, canvas.width, canvas.height); } // lädt noch
        // Überlagerung gegen eine Aufnahme, die Rust danach über sein Bild malt
        const o = rust2dOverlayCtx();
        drawTwoSided(o);    // Zweiseitig fräsen: Rohteil, Wendelinie, Stifte, andere Seite blass
        drawSplit(o);       // Großes Teil teilen: Fugen und Stück-Namen
        drawReimport(o);    // Zeichnung neu einlesen: was sich ändern würde
        drawPlotterPreview(o); // Plotter: computed knife/pen path (plotter.rs)
        drawOverlay(o, canvas);
        if (rust) rust2dOverlayDraw();
        }
        refreshToolPicker(); // Werkzeug-Auswahl an die aktuelle Auswahl anpassen
        refreshMillProfilePicker();
        refreshOps();        // Bearbeitungen der Auswahl
        refreshLaserPanel(); // Laser-Ebenen ebenso
        refreshPlasmaPanel(); // und Plasma-Schnitte
        refreshPlotterPanel(); // plotter: pen of the selection
        refreshBeds();        // Reiter der Betten (Anzahl Teile)
        refreshTwoSided();    // Abschnitt „Zweiseitig fräsen“
        // Reiter „Objekt“: ohne Auswahl nur Ebenen + Hinweis
        document.getElementById("rp-object")?.classList.toggle("no-sel", !state.selectedShapeIds.length);
      }
    };
    redraw();
    window.addEventListener("cnc-redraw", redraw);

    setupToolsHandler(state);
    initTabsEngine(redraw);
    setupUiInputs(redraw);
    initImports(state, redraw, appendToConsole, () => zoomFit());
    bindOffsetModes(state, redraw, appendToConsole);
    setTextRedraw(redraw);

    if (canvas && ctx) {
      initMouseEngine(canvas, state, redraw);
      initCommands(canvas, redraw, appendToConsole);
      initDesign3d(canvas, redraw, appendToConsole);
    }
    initHistory();
    initBeds(redraw, appendToConsole, () => zoomFit());
    setBedGuards(() => streamState.isRunning, connectedMode); // per-bed machine type: no type switch while a job runs
    setEngraveLog(appendToConsole);
    initMaterialView(redraw);         // Materialansicht (Holz, Acryl, Leder …) – Auswahl in der Werkzeugleiste   // Bildgravur: Meldungen aus dem Gravur-Fenster // mehrere Betten: Reiter über der Zeichenfläche

    if (clearBtn) clearBtn.addEventListener("click", () => {
      if (!state.shapes.length) return;
      if (!window.confirm(t("main.confirmClear"))) return;
      state.shapes = []; state.selectedShapeIds = []; redraw();
    });
    // Großes Teil teilen: erst fragen, wenn hier das Original liegt oder das Stück veraltet ist (ohne Fugen keine Frage)
    if (saveGcodeBtn) saveGcodeBtn.addEventListener("click", async () => { if (await splitOk()) exportGcodeToFile(state.shapes, appendToConsole, gcodeFileName()); });

    if (loadGcodeBtn) loadGcodeBtn.addEventListener("click", () => loadGcodeFromFile(appendToConsole));
    if (jobStartBtn) jobStartBtn.addEventListener("click", async () => {
      if (await okToStart(state.shapes, appendToConsole, showBuiltJob)) startStreaming(() => state.isDeviceConnected, appendToConsole);
    });
    // SD-Karte des Boards: schreiben und starten sind zwei getrennte Klicks
    for (const run of [false, true]) document.getElementById(run ? "btn-sd-run" : "btn-sd-write")?.addEventListener("click", async () => {
      if (await okToStart(state.shapes, appendToConsole, showBuiltJob)) cardJob(appendToConsole, run);
    });
    document.getElementById("btn-job-check")?.addEventListener("click", async () => {
      if (await okToStart(state.shapes, appendToConsole, showBuiltJob)) checkJob(appendToConsole);
    });
    document.getElementById("btn-job-resume")?.addEventListener("click", () => openResumeDialog(appendToConsole));
    if (jobPauseBtn) jobPauseBtn.addEventListener("click", () => pauseStreaming(appendToConsole));
    if (jobStopBtn) jobStopBtn.addEventListener("click", async () => {
      holdJogStop(); // fährt gerade ein gedrückter Pfeil: sofort anhalten (0x85), egal was sonst noch läuft
      noteStopPressed(); // Abläufe, die noch rechnen oder fragen (Job-Start, Kamera-Nullpunkt …), schicken danach nichts mehr
      stopSend();    // plotter: stop sending the file (plotsend.rs) – nothing happens when nothing is sent
      if (streamState.isRunning) { stopStreaming(); return; }
      if (machine.job.active) { await jobStop().catch(e => appendToConsole(`${t("log.error")} ${e}`)); return; }
      // kein Job, aber die Maschine fährt (Nullpunkt, Referenzfahrt, Makro …): auch das muss der Knopf anhalten
      if (macroRunning()) { await cancelMacro(appendToConsole); return; } // bremst und setzt selbst zurück
      if (!machine.connected || machine.protocol !== "grbl") return;
      // Antasten: den ganzen Ablauf beenden, nicht nur die eine Fahrt (sonst ginge es mit dem nächsten Schritt weiter)
      if (toolChangeBusy()) tcAbort(t("tc.why.user"), false);
      else if (probeRunning()) abortProbe(true);
      const state = machine.status.state, plan = stopPlanFor(state);
      // Der Stopp entscheidet im Fenster und sendet sofort – nichts darf ihn aufhalten. Rust (WebAssembly) rechnet
      // erst DANACH nach (checkNow, nur eine Meldung in der Konsole bei Abweichung)
      const noteStop = () => checkNow("rules_check", ["stopPlanFor", state], plan);
      if (plan === "none") { noteStop(); return; }
      appendToConsole(t("m.stopNoJob"));
      try {
        if (plan === "jog-cancel") { await realtime(RT.jogCancel); return; }
        if (plan === "hold-reset") {
          await realtime(RT.hold);
          const t0 = performance.now();
          while (!holdSettled(machine.status.state, performance.now() - t0)) await new Promise(r => setTimeout(r, 50));
        }
        await realtime(RT.reset);
      } catch (e) { appendToConsole(`${t("log.error")} ${e}`); }
      finally { noteStop(); }
    });

    // Dateien einfach aufs Fenster ziehen
    window.addEventListener("dragover", (e) => { e.preventDefault(); document.body.classList.add("drop-active"); });
    window.addEventListener("dragleave", (e) => { if (!e.relatedTarget) document.body.classList.remove("drop-active"); });
    window.addEventListener("drop", async (e) => {
      e.preventDefault();
      document.body.classList.remove("drop-active");
      const files = Array.from(e.dataTransfer?.files || []);
      for (const f of files) await importBytes(f.name, new Uint8Array(await f.arrayBuffer()));
    });

    initMachine(appendToConsole);      // Ereignisse vom Rust-Teil (Status, ok/error, Job …)
    initStreamEvents(appendToConsole);
    initConnection(appendToConsole);
    initSpindlePanel(appendToConsole); // Spindel an/aus, Laser-Testschuss, THC, Override-Regler
    initProbePanel(appendToConsole);   // Antasten: Tasterplatte, Werkzeuglängensensor
    initWorkshopPanel(appendToConsole); // Werkstatt: Absaugung/Kompressor mit dem Job schalten
    void loadRustUi().then(ui => ui?.extras_init({ t, keysWithPrefix, invoke, listen, loadGcodeFromText, log: appendToConsole })); // überwachter Ordner, Handy-Ansicht (src-ui/extras.rs)
    initVfdPanel(appendToConsole); // Frequenzumrichter der Spindel per Modbus
    initMacroPanel(appendToConsole);   // eigene G-Code-Knöpfe
    initWcsPanel(appendToConsole);     // Koordinatensystem G54–G59
    initGamepadPanel(appendToConsole); // Gamepad: fahren mit Totmann-Knopf, Knöpfe belegen
    initHoldJog(appendToConsole);      // Pfeile gedrückt halten = fahren, Loslassen = sofort anhalten
    initPinLeds(appendToConsole);      // Lämpchen für Endschalter, Taster/WLS, Tür, Not-Aus …
    initWiringPage();                  // Reiter "Anschlüsse": Anschlusspläne für die Boards
    initAboutDialog(appendToConsole);  // ⓘ oben rechts: Version + Updates
    initSupport();                     // ❤️ oben rechts: freiwillig unterstützen
    initCamera(appendToConsole);       // 📷 oben rechts: Kamera-Fenster, Bild auf der Arbeitsfläche, Ausrichten
    if (restored > 0) appendToConsole(t("store.restored", { n: restored }));
    initUpdater(appendToConsole);      // Update-Prüfung über GitHub (aus, solange kein Repository eingetragen ist)
    initProjectSafety(appendToConsole).catch(e => console.warn(e)); // Schließen: "Speichern?", automatische Sicherung, Wiederherstellen
    initSettingsPage(appendToConsole); // $$-Einstellungen (Reiter "Kalibrieren")
    initFlashPage(appendToConsole);    // Firmware flashen (Reiter "Board flashen")
    initLanguageMenu(document.getElementById("language-menu"), appendToConsole);
    initThemeButton(document.getElementById("theme-btn")); // ☀️/🌙 oben rechts: hell / dunkel
    initUnitButton(document.getElementById("unit-btn"));   // mm / in oben rechts

    // ---- Simulation ----
    initSimulation(document.getElementById("tab-sim"), appendToConsole);
    // rechtes Panel breiter/schmaler ziehen (CAM und Simulation, Breite wird gemerkt)
    attachPanelResizer(document.querySelector<HTMLElement>(".main-content"), rightContainer, "cam");
    attachConsoleResizer(document.getElementById("rp-console"));
    attachPanelResizer(document.querySelector<HTMLElement>("#tab-sim .sim-layout"), document.querySelector<HTMLElement>("#tab-sim .sim-side"), "sim");
    const openSimTab = () => (document.querySelector('.tab-navigation [data-tab="tab-sim"]') as HTMLElement | null)?.click();
    // „Zur Maschine“: Job aus der Zeichnung, dann in der Simulation ansehen. Gestartet wird nie von selbst
    function showBuiltJob() {
      // runde Drehachse: die Simulation zeigt die abgewickelte Fläche, der Job bleibt der echte
      if (rotary.on && !isPlasma() && !isLathe() && !isPrism(rotary)) document.getElementById("btn-simulate")?.click();
      else openSimTab();
    }
    document.getElementById("btn-to-machine")?.addEventListener("click", async () => {
      // Zweiseitig, Rückseite: erst fragen, ob das Rohteil gewendet auf den Stiften liegt (jobFlow.ts)
      if (!(await okToBuild())) return;
      if (await buildJob(state.shapes, appendToConsole)) showBuiltJob();
    });
    // Job-Leiste: was als Nächstes dran ist, ist der farbige Knopf. Stopp oben, solange ein Job läuft (auch in den anderen Reitern)
    const toMachineBtn = document.getElementById("btn-to-machine"), headerStop = document.getElementById("header-stop");
    headerStop?.addEventListener("click", () => jobStopBtn?.click());
    setInterval(() => {
      const hasJob = streamState.loadedLines.length > 0;
      toMachineBtn?.classList.toggle("btn-primary", !hasJob);
      toMachineBtn?.classList.toggle("btn-secondary", hasJob);
      jobStartBtn?.classList.toggle("btn-primary", hasJob);
      jobStartBtn?.classList.toggle("btn-secondary", !hasJob);
      if (headerStop) headerStop.style.display = streamState.isRunning || sendState.sending ? "" : "none";
    }, 300);
    document.getElementById("btn-simulate")?.addEventListener("click", async () => {
      if (isLathe()) { openLatheDialog(appendToConsole, redraw); return; } // Drehen hat seine eigene Simulation
      // Eckig/Vieleck: die Simulation braucht den echten G-Code mit den Drehungen auf die Flächen
      const prism = rotary.on && !isPlasma() && !isLathe() && isPrism(rotary);
      // geprüfter Weg wie „Zur Maschine“ (in der App rechnet Rust, cam.ts daneben) – derselbe G-Code wie bisher
      const res = await generateGcodeFull(state.shapes, { flat: !prism, preview: true }), gcode = res.gcode;
      if (!gcode) { appendToConsole(res.none); return; }
      res.warnings.forEach(w => appendToConsole(`${t("log.warning")} ${w}`));
      res.notes.forEach(n => appendToConsole(n));
      if (rotary.on && !isPlasma() && !isLathe()) appendToConsole(rotary.shape === "round" ? t("rot.simFlat", { d: rotary.diameter }) : t("rot.simShape", { name: t("rot.shape." + rotary.shape) }));
      setSimProgram(gcode.split("\n"), designLabel(), "design");
      openSimTab();
    });
    document.getElementById("btn-cost")?.addEventListener("click", () => openCostDialog(state.shapes, appendToConsole));
    document.getElementById("btn-sim-job")?.addEventListener("click", () => {
      if (!streamState.loadedLines.length) { appendToConsole(t("stream.noGcode")); return; }
      setSimProgram(streamState.loadedLines, t("sim.loadedJob"), "job");
      openSimTab();
    });
    window.addEventListener("cnc-language-changed", () => { renderToolTable(); relabelBeds(); redraw(); });
    initCollapsibleMenus();
    initCommandPalette();
    setTimeout(welcomeOnFirstStart, 800);
    initLightBurnTooltips();
    initToolLibrary();
    initToolPage();                    // Reiter "Werkzeuge": Fräswerkzeuge
    initLibraryTab(appendToConsole);   // im selben Reiter: Laser-/Plasma-Bibliothek + Export/Import/Sicherung
    initToolPicker(redraw);
    initMillProfilePicker(redraw);
    initOpsPanel(redraw, appendToConsole);
    initLaserPanel(redraw);
    initRotaryPanel(redraw);           // Drehachse (Reiter Lasern) + 3D-Vorschau
    initPlasmaPanel(redraw, appendToConsole);
    initPlotterPanel(redraw, appendToConsole);
    initLathePanel(appendToConsole, redraw);
    initLibSync(appendToConsole);      // Werkstatt-Sync: Bibliotheken über einen gemeinsamen Ordner abgleichen
    initStockPanel(redraw, appendToConsole);
    initPlacesPanel(redraw, appendToConsole); // feste Spannplätze: Nullpunkt aus gemerkter Stelle
    initDrawingZero();
    initTwoSidedPanel(redraw, appendToConsole);
    initSplitPanel(redraw, appendToConsole); // Großes Teil teilen: Fugen auf der Zeichenfläche ziehen
    initMachineWizard(redraw, appendToConsole);
    initJobTools(appendToConsole);      // Rahmen abfahren, .rd speichern

    const updateBedInfo = () => {
      if (bedInfo) bedInfo.textContent = `${fmtLenShort(Number(bedWInput?.value) || 300, 1)} × ${fmtLenShort(Number(bedHInput?.value) || 300, 1)} ${unitName()}`;
      redraw();
    };

    // Canvas immer genau so groß wie der freie Platz (auch wenn sich Leisten/Fenster ändern)
    let firstResize = true;
    const resizeCanvas = () => {
      if (!canvas) return;
      const rect = canvas.parentElement?.getBoundingClientRect();
      if (!rect || rect.width < 10 || rect.height < 10) return;
      const w = Math.floor(rect.width), h = Math.floor(rect.height);
      if (canvas.width === w && canvas.height === h && !firstResize) return;
      canvas.width = w;
      canvas.height = h;
      if (firstResize) { firstResize = false; zoomFit(); }
      redraw();
    };
    window.addEventListener("resize", resizeCanvas);
    if (canvas?.parentElement && "ResizeObserver" in window) new ResizeObserver(resizeCanvas).observe(canvas.parentElement);
    if (bedWInput) bedWInput.addEventListener("input", updateBedInfo);
    if (bedHInput) bedHInput.addEventListener("input", updateBedInfo);
    updateBedInfo();
    setTimeout(resizeCanvas, 50);
  }, 30);
});
