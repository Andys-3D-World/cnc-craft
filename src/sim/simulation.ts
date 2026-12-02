/**
 * SIMULATIONS-REITER
 *
 * Zeigt G-Code als 3D-Bahnen und spielt ihn ab – vor dem Fräsen (aus der Zeichnung oder
 * einer geladenen Datei) und live während des echten Jobs.
 *
 * Tasten (wenn der Reiter offen ist): Leertaste = Abspielen/Pause, Pos1/Ende = Anfang/Ende,
 * Pfeil links/rechts = eine Bewegung zurück/vor.
 *
 * Bahn anklicken = passende G-Code-Zeile springt ins Bild und leuchtet; Zeile anklicken = ihre Bahn leuchtet.
 *
 * MATERIAL (Fräse): statt der Bahnen das Rohteil, das beim Abspielen (und live beim echten Job) abgetragen wird –
 * mit Fräser, Spannmutter und Spindel (simCarve.ts, simCarveGl.ts). Fräser je Abschnitt aus den Kommentaren des
 * G-Codes (Name aus der Werkzeug-Bibliothek, sonst „D=…“), Rohteil-Größe aus der Rohteil-Verwaltung (stock.ts).
 * Eilgang ins Material oder Halter am Material -> Warnung mit Zeile.
 *
 * G-CODE BEARBEITEN (✏️): Zeilen ändern (Doppelklick/Enter), löschen (Entf), einfügen (M0, F …),
 * Rückgängig (Strg+Z). „Übernehmen“ macht den Text zum Job. Läuft der Job schon, darf nur geändert werden,
 * was die Maschine noch nicht bekommen hat (Sicherheitsabstand, siehe liveEditFloor) – mit Rückfrage.
 */
import { LatheView, latheScene, xFactor } from "../lathe/latheView";
import { movesFromProgram } from "../lathe/latheSim";
import { latheSettings, latheTools } from "../lathe/latheJob";
import { measured, type MPoint } from "./simMeasure";
import { t, T, tip, tMm } from "../i18n/i18n";
import { motionLimits } from "./motionLimits";
import { MODE_CHANGED, getMachineMode, isLaser, isLathe, isPlasma } from "../machineMode";
import { zonesFromShapes } from "../keepOutShapes";
import { state as appState } from "../main";
import { SimProgram, MOVE_CUT, MOVE_RAPID, parseGcodeProgram, positionAt, firstMoveOfLine, timeBeforeLine } from "./gcodeParser";
import { parseGcodeAsync, WORKER_MIN_LINES } from "./parseAsync";
import { SimView, ViewPreset } from "./simView";
import { loadGcodeFromText, streamState, liveEditFloor, patchRunningJob } from "../machineStream";
import { buildJob, okToBuild } from "../jobFlow";
import { activeSetup } from "../twoSidedJob";
import { skinInfo } from "../skinNotes";
import { machine, setOverride, MACHINE_EVENT } from "../machine";
import { bedSizeMm } from "../editor/editorState";
import { openResumeDialog } from "../ui/resumeDialog";
import type { WrapSimOpts } from "./rotarySim";
import { wrapFromRust } from "./rotarySimRust";
import { importInApp } from "../importers/importRust";
import { rotary } from "../rotary";
import { refRadius } from "../rotaryStock";
import { LiveCarve, toolSections, type WarnKind, type CarveKind, type LiveCarveOptions } from "./simCarve";
import { activeLayer, laserSettings } from "../laserLayers";
import { activeCut } from "../plasmaCuts";
import { getStock } from "../stock";
import { getTools, activeTool } from "../toolLibrary";
import { materialView, materialById } from "../materialView";
import { ascii as gcAscii, allBuiltinTexts } from "../i18n/i18n";
import type { ToolGeom } from "../toolGraphics";
import { fmtLen, fmtLenU, fmtLong, unitName } from "../units";
import { esc } from "../setupSheet";
import type { SimNote } from "./simNotes";
import { lineHtml } from "../gcodeRef";
import { openGcodeRef, refTip } from "../ui/gcodeRefDialog";
import { nextStop, scaledTime, stepLine, type Stop } from "./simStops";
import { ruleNow } from "../ruleCheckRust";
import { rustNowRaw } from "../wasm/rustNow";
import { EXAMPLES, SNIPPETS } from "./examples";
import { slow } from "../devTiming";

type Source = "design" | "job" | "example" | "none";

const ROW_H = 18;
const SPEEDS = [1, 2, 5, 10, 25, 50, 100, 250, 1000];

let view: SimView;
let prog: SimProgram | null = null;
let source: Source = "none";
let label = "";
let simTime = 0;
let playing = false;
let started = false;        // wurde abgespielt/gescrubbt? (sonst alles "fertig" zeigen)
let speed = 10;
// Anhalten beim Abspielen (simStops.ts) – nur auf dem Bildschirm, nie an der Maschine
let single = false;
let stopAtHalts = true;
const breaks = new Set<number>();
let halts: number[] = [];
let feedPct = 100;          // Vorschub-Regler der Simulation in %
let live = false;
let lastFrame = 0;
let log: (s: string) => void = () => {};
let $: <T extends HTMLElement>(id: string) => T;
let hiLine = -1;            // hervorgehobene Zeile (Bahn gelb)
let keepViewOnce = false;   // nächstes geladenes Programm: Kamera nicht neu einpassen (nach „Übernehmen“)
let loadSeq = 0;            // jede neue Ladung zählt hoch – ein älteres Ergebnis aus dem Hintergrund wird dann verworfen
let preparing = false;      // großes Programm wird gerade im Hintergrund gelesen (parseAsync.ts)

// Live mit echter Maschine: „ok“ heißt bei GRBL nur „im Puffer“, nicht „gefahren“ – grblHAL puffert viele Zeilen voraus.
// Deshalb folgt das Werkzeug der gemeldeten Position (Statusbericht, ~5× pro Sekunde). Dazwischen läuft es mit dem
// GEMESSENEN Tempo weiter (die Zeitschätzung kennt z. B. keine Übertragung und keine Überschreibungen) und gleitet weich zum Ziel, statt zu springen.
const LIVE_TOL = 0.1;       // mm: so nah muss die Position an einer Bahn liegen
const LIVE_EASE = 0.12;     // s: Zeitkonstante, mit der die Anzeige dem Ziel folgt
let liveIdx = 0;            // frühestmögliche Bewegung (die Maschine fährt im Programm nie zurück)
let liveMaxLine = 0;        // bis zu dieser Zeile hat die Maschine Zeilen angenommen (Puffer)
let liveT = 0;              // zuletzt gemessene Programmzeit
let liveAt = 0;             // wann gemessen (performance.now, 0 = noch nie)
let liveRate = 1;           // gemessenes Tempo: Programm-Sekunden je echter Sekunde
let liveFrame = 0;

// Bearbeiten
let editing = false;
let editLive = false;       // Bearbeitung eines laufenden Jobs (nur ungesendete Zeilen)
let editBase: string[] = [];
let draft: string[] = [];
let undoStack: string[][] = [];
let redoStack: string[][] = [];
let selLine = -1;
let edRow = -1;             // Zeile mit offenem Eingabefeld
let edInput: HTMLInputElement | null = null;
let rerendering = false;

// Material
const KEY_MATERIAL = "cnc_craft_sim_material";
let showMaterial = true;
const KEY_MACHINE = "cnc_craft_sim_machine";
try { showMaterial = localStorage.getItem(KEY_MATERIAL) !== "0"; } catch { /* egal */ }
let thickOverride = 0;      // Materialdicke von Hand (0 = tiefster Schnitt)
let carveShown = -1;        // zuletzt angezeigter Stand der Warnungen
let glWarned = false;       // „braucht WebGL2“ nur einmal melden

export function initSimulation(container: HTMLElement | null, appendToConsole: (s: string) => void) {
  watchFrames();
  if (!container) return;
  log = appendToConsole;
  container.innerHTML = `
    <div class="sim-layout">
      <div class="sim-main">
        <div class="sim-toolbar">
          <span class="sim-source" id="sim-source">${t("sim.noProgram")}</span>
          <span style="flex:1"></span>
          <select id="sim-example" class="sim-example" ${tip("sim.exTip")}>
            <option value="">📁 ${t("sim.exTitle")}</option>
            ${EXAMPLES.map(x => `<option value="${x.id}">${t("sim.ex." + x.id)}</option>`).join("")}
          </select>
          <div class="sim-seg">
            <button class="sim-btn" data-view="top" ${tip("sim.viewTopTip")}>${T("sim.viewTop")}</button>
            <button class="sim-btn" data-view="iso" ${tip("sim.view3dTip")}>${T("sim.view3d")}</button>
            <button class="sim-btn" data-view="front" ${tip("sim.viewFrontTip")}>${T("sim.viewFront")}</button>
            <button class="sim-btn" id="sim-fit" ${tip("sim.fitTip")}>⛶</button>
          </div>
          <button class="sim-btn" id="sim-measure" aria-pressed="false" ${tip("sim.measureTip")}>📏 ${T("sim.measure")}</button>
          <label class="sim-check"><input type="checkbox" id="sim-rapids" checked> ${T("sim.showRapids")}</label>
          <div class="sim-seg" id="sim-mat-seg">
            <button class="sim-btn" id="sim-mat-on" ${tip("sim.materialTip")}>🪵 ${T("sim.material")}</button>
            <button class="sim-btn" id="sim-mat-off" ${tip("sim.pathsOnlyTip")}>〰 ${T("sim.pathsOnly")}</button>
          </div>
          <label class="sim-check" id="sim-machine-row" style="display:none" ${tip("sim.machineTip")}><input type="checkbox" id="sim-machine"> ${T("sim.machine")}</label>
          <label class="sim-check" id="sim-lathe-row" style="display:none" ${tip("sim.latheCutTip")}><input type="checkbox" id="sim-lathe-cut"> ${T("sim.latheCut")}</label>
          <label class="sim-check" id="sim-thick-row" ${tip("sim.thickTip")}>${T("sim.thick")}
            <input type="number" id="sim-thick" class="sim-thick" min="0.2" max="160" step="0.5"> mm</label>
        </div>
        <div class="sim-canvas-holder">
          <canvas id="sim-canvas"></canvas>
          <canvas id="sim-lathe" style="display:none;position:absolute;inset:0;width:100%;height:100%;cursor:grab;"></canvas>
          <div class="sim-measure" id="sim-measure-box" style="display:none"></div>
          <div class="sim-live" id="sim-live" style="display:none">● LIVE</div>
          <div class="sim-carve-busy" id="sim-carve-busy" style="display:none"></div>
          <div class="sim-legend sim-legend-mat" id="sim-legend-mat" style="display:none"></div>
          <div class="sim-legend" id="sim-legend-paths">
            <span><i style="background:#7ff3ff"></i><i style="background:#3b8cff"></i><i style="background:#c03ce0"></i> ${T("sim.legendCut")}</span>
            <span><i class="dash" style="border-color:#ff9a3c"></i> ${T("sim.legendRapid")}</span>
            <span><i class="dash" style="border-color:#9aa0b4"></i> ${T("sim.legendTravel")}</span>
          </div>
          <div class="sim-empty" id="sim-empty">${T("sim.emptyHint")}</div>
        </div>
        <div class="sim-controls">
          <button class="sim-btn" id="sim-start" ${tip("sim.toStartTip")}>⏮</button>
          <button class="sim-btn sim-play" id="sim-play" ${tip("sim.playTip")}>▶</button>
          <button class="sim-btn" id="sim-end" ${tip("sim.toEndTip")}>⏭</button>
          <select id="sim-speed" ${tip("sim.speedTip")}>
            ${SPEEDS.map(s => `<option value="${s}" ${s === speed ? "selected" : ""}>${s}×</option>`).join("")}
          </select>
          <input type="range" id="sim-slider" min="0" max="1000" step="1" value="0">
          <span class="sim-time" id="sim-time">0:00 / 0:00</span>
        </div>
        <div class="sim-controls sim-controls2">
          <button class="sim-btn" id="sim-prev" ${tip("sim.prevTip")}>◂|</button>
          <button class="sim-btn" id="sim-next" ${tip("sim.nextTip")}>|▸</button>
          <label class="sim-check" ${tip("sim.singleTip")}><input type="checkbox" id="sim-single"> ${T("sim.single")}</label>
          <label class="sim-check" ${tip("sim.haltTip")}><input type="checkbox" id="sim-halt" checked> ${T("sim.halt")}</label>
          <label class="sim-check sim-feed" ${tip("sim.feedTip")}>${T("sim.feed")} <input type="range" id="sim-feed" min="10" max="200" step="5" value="100"> <b id="sim-feed-val">100 %</b></label>
          <span class="sim-stop-msg" id="sim-stop-msg"></span>
        </div>
      </div>

      <aside class="sim-side">
        <div class="sim-box">
          <h4>${T("sim.info")}</h4>
          <div class="sim-info" id="sim-info"></div>
        </div>
        <div class="sim-box sim-warn-box" id="sim-note-box" style="display:none">
          <h4>⚠ <span id="sim-note-title"></span> <span id="sim-note-n"></span></h4>
          <div class="sim-warn-list" id="sim-note-list"></div>
        </div>
        <div class="sim-box sim-warn-box" id="sim-warn-box" style="display:none">
          <h4>⚠ ${T("sim.warnTitle")} <span id="sim-warn-n"></span></h4>
          <div class="sim-warn-list" id="sim-warn-list"></div>
        </div>
        <div class="sim-box">
          <h4>${T("sim.job")}</h4>
          <button id="sim-to-job" class="btn-secondary" ${tip("sim.toJobTip")}>📥 ${T("sim.toJob")}</button>
          <div class="sim-job-row">
            <button id="sim-job-start" class="btn-primary">▶ ${T("rp.start")}</button>
            <button id="sim-job-pause" class="btn-secondary">⏸ ${T("rp.pause")}</button>
            <button id="sim-job-stop" class="btn-secondary sim-stop" ${tip("rp.stopTip")}>⏹ ${T("rp.stop")}</button>
          </div>
          <button id="sim-job-resume" class="btn-secondary not-lathe" ${tip("res.simTip")}>⏭ ${T("res.simBtn")}</button>
          <div class="sim-job-state" id="sim-job-state"></div>
        </div>
        <div class="sim-box sim-code-box">
          <h4>${T("sim.code")} <span id="sim-line-info"></span>
            <button class="sim-btn sim-ed-toggle" id="sim-ref" ${tip("gref.btnTip")}>📚</button>
            <button class="sim-btn sim-ed-toggle" id="sim-ed-toggle" ${tip("sim.ed.editTip")}>✏️ ${T("sim.ed.edit")}</button></h4>
          <div class="sim-ed-bar" id="sim-ed-bar" style="display:none">
            <button class="sim-btn" id="sim-ed-undo" ${tip("sim.ed.undoTip")}>↶</button>
            <button class="sim-btn" id="sim-ed-redo" ${tip("sim.ed.redoTip")}>↷</button>
            <button class="sim-btn" id="sim-ed-change" ${tip("sim.ed.changeTip")}>✎</button>
            <button class="sim-btn" id="sim-ed-del" ${tip("sim.ed.delTip")}>🗑</button>
            <select id="sim-ed-ins" ${tip("sim.ed.insTip")}>
              <option value="">＋ ${t("sim.ed.insert")}</option>
              <option value="blank">${t("sim.ed.insBlank")}</option>
              <option value="M0">M0 – ${t("sim.ed.insPause")}</option>
              <option value="F">F… – ${t("sim.ed.insFeed")}</option>
              <option value="G4">G4 P1 – ${t("sim.ed.insDwell")}</option>
              <optgroup label="${t("sim.snTitle")}">
                ${SNIPPETS.map(x => `<option value="sn:${x.id}">${t("sim.sn." + x.id)}</option>`).join("")}
              </optgroup>
            </select>
            <span style="flex:1"></span>
            <button class="btn-primary" id="sim-ed-apply">✓ ${T("sim.ed.apply")}</button>
            <button class="btn-secondary" id="sim-ed-cancel" ${tip("sim.ed.cancelTip")}>✕</button>
          </div>
          <div class="sim-ed-note" id="sim-ed-note" style="display:none">
            <div id="sim-ed-hint"></div>
            <div id="sim-ed-msg" class="sim-warn"></div>
            <div id="sim-ed-ov" class="sim-ed-ov">
              <div>${T("sim.ed.ovHint")}</div>
              <div class="sim-ed-ov-row"><b>${T("sim.ed.ovFeed")}</b>
                <button class="sim-btn" data-ov="feed:-10">−10%</button><button class="sim-btn" data-ov="feed:100">100%</button><button class="sim-btn" data-ov="feed:10">+10%</button>
                <i id="sim-ed-ovf"></i></div>
              <div class="sim-ed-ov-row"><b>${T("sim.ed.ovSpindle")}</b>
                <button class="sim-btn" data-ov="spindle:-10">−10%</button><button class="sim-btn" data-ov="spindle:100">100%</button><button class="sim-btn" data-ov="spindle:10">+10%</button>
                <i id="sim-ed-ovs"></i></div>
            </div>
          </div>
          <div class="sim-code" id="sim-code"><div id="sim-code-inner"></div></div>
        </div>
      </aside>
    </div>`;

  $ = <T extends HTMLElement>(id: string) => container.querySelector("#" + id) as T;
  const canvas = $<HTMLCanvasElement>("sim-canvas");
  view = new SimView(canvas);
  // Bahn angeklickt -> Zeile zeigen (und die Simulation dorthin, wenn kein echter Job läuft)
  view.onPick = (line, move) => {
    if (!prog) return;
    selectLine(line);
    if (line < 0) return;
    if (!live && move >= 0) { playing = false; seek(moveEnd(move)); }
    scrollCodeTo(line, true);
  };

  // Messen: zwei Punkte anklicken
  const showMeasure = (pts: MPoint[], hover: MPoint | null) => {
    const box = $("sim-measure-box"), n = (v: number) => v.toFixed(2);
    const at = (p: MPoint) => `X ${n(p.x)}  Y ${n(p.y)}  Z ${n(p.z)}`;
    const lines: string[] = [];
    if (pts.length === 2) {
      const m = measured(pts[0], pts[1]);
      lines.push(`${t("sim.mDist")} ${n(m.d3)} mm`, `ΔX ${n(m.dx)}  ΔY ${n(m.dy)}  ΔZ ${n(m.dz)}`, `${t("sim.mFlat")} ${n(m.xy)} mm · ${n(m.angle)}°`);
    } else lines.push(t(pts.length ? "sim.mSecond" : prog?.rotary ? "sim.mRotary" : "sim.mFirst"));
    if (hover) lines.push(at(hover));
    const mat = view.material;
    if (view.materialOn && mat && pts.some(p => p.kind === "surface")) lines.push(t("sim.mAcc", { c: mat.cell.toFixed(2) }));
    box.textContent = lines.join("\n");
  };
  view.onMeasure = showMeasure;
  const setMeasure = (on: boolean) => {
    view.setMeasuring(on);
    $("sim-measure").classList.toggle("active", on);
    $("sim-measure").setAttribute("aria-pressed", String(on));
    $("sim-measure-box").style.display = on ? "" : "none";
    if (on) showMeasure([], null);
  };
  $("sim-measure").addEventListener("click", () => setMeasure(!view.measuring));

  // Canvas-Größe an den Platz anpassen
  const holder = canvas.parentElement!;
  const resize = () => {
    const r = holder.getBoundingClientRect();
    if (r.width < 10 || r.height < 10) return;
    const w = Math.floor(r.width), h = Math.floor(r.height);
    if (canvas.width !== w || canvas.height !== h) {
      const first = canvas.width === 300 && canvas.height === 150; // Standardgröße
      canvas.width = w; canvas.height = h;
      if (first) view.fit(); else view.invalidate();
    }
  };
  new ResizeObserver(resize).observe(holder);

  // ---- Bedienelemente ----
  container.querySelectorAll<HTMLButtonElement>("[data-view]").forEach(b =>
    b.addEventListener("click", () => { view.setView(b.dataset.view as ViewPreset); latheView?.preset(b.dataset.view as ViewPreset); }));
  $("sim-fit").addEventListener("click", () => { view.fit(); latheView?.preset("iso"); });
  $<HTMLInputElement>("sim-lathe-cut").addEventListener("change", e => { if (latheView) { latheView.cut = (e.target as HTMLInputElement).checked; latheView.update(true); } });
  for (const ev of ["cnc-lathe-changed", "cnc-lathe-tools"]) window.addEventListener(ev, () => { if (isLathe()) rebuildCarve(); });
  $<HTMLInputElement>("sim-rapids").addEventListener("change", e => { view.showRapids = (e.target as HTMLInputElement).checked; view.invalidate(); if (latheView) { latheView.showPaths = view.showRapids; latheView.update(true); } });
  const setMaterial = (on: boolean) => {
    showMaterial = on;
    try { localStorage.setItem(KEY_MATERIAL, on ? "1" : "0"); } catch { /* egal */ }
    view.showMaterial = on;
    view.syncMaterial();
    view.invalidate();
    updateCarveUI(true);
  };
  $("sim-mat-on").addEventListener("click", () => setMaterial(true));
  $("sim-mat-off").addEventListener("click", () => setMaterial(false));
  $<HTMLInputElement>("sim-thick").addEventListener("change", e => {
    const v = parseFloat((e.target as HTMLInputElement).value);
    thickOverride = v > 0 ? Math.min(160, v) : 0;
    rebuildCarve();
  });
  const machineBox = $<HTMLInputElement>("sim-machine");
  try { view.showMachine = localStorage.getItem(KEY_MACHINE) !== "0"; } catch { /* egal */ }
  machineBox.checked = view.showMachine;
  machineBox.addEventListener("change", () => { view.showMachine = machineBox.checked; try { localStorage.setItem(KEY_MACHINE, machineBox.checked ? "1" : "0"); } catch { /* egal */ } view.invalidate(); });
  view.showMaterial = showMaterial;
  view.onChange = () => updateCarveUI(true);
  // Warnung angeklickt -> Zeile zeigen, Simulation dorthin
  for (const id of ["sim-warn-list", "sim-note-list"]) $(id).addEventListener("click", e => {
    const row = (e.target as HTMLElement).closest("[data-wline]") as HTMLElement | null;
    if (!row || !prog) return;
    const line = parseInt(row.dataset.wline!, 10);
    selectLine(line);
    if (!live) { const i = firstMoveOfLine(prog, line); playing = false; seek(i < prog.n ? moveEnd(i) : prog.totalTime); }
    scrollCodeTo(line, true);
  });
  // Rohteil, Material-Farbe, Werkzeuge oder Maschinenart geändert -> neu rechnen
  window.addEventListener("cnc-stock-changed", () => rebuildCarve());
  // anderes Material in der Werkzeugleiste: nur das Aussehen tauschen
  document.addEventListener("change", e => { if ((e.target as HTMLElement)?.id === "opt-material") { setLook(); view.invalidate(); } });
  window.addEventListener(MODE_CHANGED, () => rebuildCarve());
  window.addEventListener("cnc-laser-layers-changed", () => { if (isLaser()) rebuildCarve(); });
  window.addEventListener("cnc-plasma-changed", () => { if (isPlasma()) rebuildCarve(); });
  $("sim-play").addEventListener("click", togglePlay);
  $("sim-start").addEventListener("click", () => { seek(0); });
  $("sim-end").addEventListener("click", () => { if (prog) seek(prog.totalTime); });
  $<HTMLSelectElement>("sim-speed").addEventListener("change", e => { speed = parseFloat((e.target as HTMLSelectElement).value); });
  $<HTMLInputElement>("sim-slider").addEventListener("input", e => {
    if (!prog) return;
    playing = false;
    seek((parseFloat((e.target as HTMLInputElement).value) / 1000) * prog.totalTime);
  });

  $("sim-ref").addEventListener("click", () => openGcodeRef());
  $<HTMLInputElement>("sim-single").addEventListener("change", e => { single = (e.target as HTMLInputElement).checked; });
  $<HTMLInputElement>("sim-halt").addEventListener("change", e => { stopAtHalts = (e.target as HTMLInputElement).checked; });
  $<HTMLInputElement>("sim-feed").addEventListener("input", e => { feedPct = parseFloat((e.target as HTMLInputElement).value) || 100; updateFeed(); });
  for (const [id, dir] of [["sim-prev", -1], ["sim-next", 1]] as const) $(id).addEventListener("click", () => {
    if (!prog || live) return;
    playing = false;
    seek(stepLine(prog, simTime, dir));
  });
  $<HTMLSelectElement>("sim-example").addEventListener("change", e => {
    const sel = e.target as HTMLSelectElement, x = EXAMPLES.find(v => v.id === sel.value);
    sel.value = "";
    if (!x) return;
    // läuft ein Job, bleibt seine Anzeige stehen; offene Änderungen nicht stillschweigend verwerfen
    if (streamState.isRunning) { log(t("stream.alreadyRunning")); return; }
    if (editing) { showEditMsg(t("sim.exEdit")); return; }
    setSimProgram(x.lines.slice(), t("sim.ex." + x.id), "example");
    log(t("sim.exLoaded", { name: t("sim.ex." + x.id) }));
  });

  $("sim-to-job").addEventListener("click", () => {
    // echter G-Code aus der Zeichnung (die Vorschau kann bei der Drehachse abgewickelt sein)
    if (prog) void okToBuild().then(ok => { if (ok) void buildJob(appState.shapes, log); });
  });
  $("sim-job-start").addEventListener("click", () => document.getElementById("btn-job-start")?.click());
  $("sim-job-pause").addEventListener("click", () => document.getElementById("btn-job-pause")?.click());
  $("sim-job-stop").addEventListener("click", () => document.getElementById("btn-job-stop")?.click());
  // Fortsetzen ab der Zeile, an der die Simulation gerade steht
  $("sim-job-resume").addEventListener("click", () => {
    if (!prog || source !== "job" || streamState.isRunning) { log(t(streamState.isRunning ? "stream.alreadyRunning" : "res.needJob")); return; }
    // angeklickte Zeile (G-Code-Liste oder Bahn) hat Vorrang, sonst die Stelle der Simulation
    if (hiLine >= 0) { openResumeDialog(log, hiLine); return; }
    const p = positionAt(prog, simTime);
    openResumeDialog(log, p.i >= 0 ? prog.line[p.i] : undefined);
  });
  // Dialog „Job fortsetzen“: Simulation an die gewählte Stelle
  window.addEventListener("cnc-sim-seek-line", (e: any) => {
    if (!prog || source !== "job" || live) return;
    playing = false;
    seek(timeBeforeLine(prog, e.detail.line));
    scrollCodeTo(e.detail.line);
  });

  // G-Code-Liste (nur sichtbare Zeilen werden gebaut -> auch riesige Dateien bleiben flüssig)
  const code = $("sim-code");
  code.addEventListener("scroll", renderCodeList);
  code.addEventListener("click", e => {
    if ((e.target as HTMLElement).tagName === "INPUT") return;
    const row = (e.target as HTMLElement).closest("[data-line]") as HTMLElement | null;
    if (!row || !prog) return;
    const line = parseInt(row.dataset.line!, 10);
    // Zeilennummer angeklickt: Haltepunkt an/aus
    if ((e.target as HTMLElement).classList.contains("sim-ln") && !editing) {
      if (!breaks.delete(line)) breaks.add(line);
      renderCodeList();
      return;
    }
    selectLine(line);
    if (live) { renderCodeList(); return; }
    const i = firstMoveOfLine(prog, line);
    playing = false;
    seek(i < prog.n ? moveEnd(i) : prog.totalTime);
  });
  code.addEventListener("dblclick", e => {
    const row = (e.target as HTMLElement).closest("[data-line]") as HTMLElement | null;
    if (!row || !prog) return;
    if (!editing) enterEdit();
    if (editing) openInput(parseInt(row.dataset.line!, 10));
  });

  // ---- Bearbeiten ----
  $("sim-ed-toggle").addEventListener("click", () => { if (editing) leaveEdit(true); else enterEdit(); });
  $("sim-ed-undo").addEventListener("click", undo);
  $("sim-ed-redo").addEventListener("click", redo);
  $("sim-ed-change").addEventListener("click", () => { if (selLine >= 0) openInput(selLine); });
  $("sim-ed-del").addEventListener("click", deleteSelected);
  $<HTMLSelectElement>("sim-ed-ins").addEventListener("change", e => {
    const sel = e.target as HTMLSelectElement;
    const v = sel.value;
    sel.value = "";
    if (v) insertLine(v);
  });
  $("sim-ed-apply").addEventListener("click", () => { void applyEdit(); });
  $("sim-ed-cancel").addEventListener("click", () => leaveEdit(true));
  container.querySelectorAll<HTMLButtonElement>("[data-ov]").forEach(b => b.addEventListener("click", () => {
    const [kind, v] = b.dataset.ov!.split(":") as ["feed" | "spindle", string];
    const step = parseInt(v, 10);
    const cur = machine.status.ov[kind === "feed" ? 0 : 2];
    void setOverride(kind, step === 100 ? 100 : cur + step).then(updateEditUI);
  }));

  // ---- Job-Ereignisse ----
  window.addEventListener("cnc-job-loaded", (e: any) => {
    // neuer Job: offene Bearbeitung gehört zum alten Text
    if (editing) closeEdit();
    setSimProgram(e.detail.lines, e.detail.label, "job");
  });
  // laufender Job wurde geändert (Live-Bearbeitung): neue Zeilen anzeigen, Kamera und Fortschritt bleiben
  window.addEventListener("cnc-job-patched", (e: any) => {
    if (source !== "job") return;
    prog = parseSim(e.detail.lines);
    view.replaceProgram(prog);
    rebuildCarve();
    if (live || started) { simTime = timeBeforeLine(prog, streamState.currentLine); }
    updateInfo();
    applyTime(false);
    if (live && streamState.onMachine) followMachine();
  });
  window.addEventListener("cnc-job-progress", (e: any) => {
    const d = e.detail;
    if (editing) {
      // Job startet während der Bearbeitung: bisher Geändertes passt nicht mehr zu dem, was die Maschine fährt
      if (d.running && !editLive && source === "job") { leaveEdit(true); showEditMsg(t("sim.ed.discardedStart")); log(t("sim.ed.discardedStart")); }
      else if (!d.running && editLive) editLive = false; // Job fertig: weiter bearbeiten, „Übernehmen“ lädt dann neu
    }
    if (source !== "job" || !prog) { updateJobState(); updateEditUI(); return; }
    if (d.running && !live) { liveIdx = 0; liveAt = 0; liveRate = 1; }
    live = d.running;
    view.live = live;
    if (live && streamState.onMachine) {
      // echte Maschine: Puffer-Grenze merken, Position kommt aus dem Statusbericht
      playing = false;
      started = true;
      liveMaxLine = d.line;
      followMachine();
    } else if (d.running || d.line > 0) {
      liveAt = 0;
      playing = false;
      started = true;
      simTime = timeBeforeLine(prog, d.line);
      applyTime(!editing);
    }
    updateJobState();
    updateEditUI();
  });

  window.addEventListener(MACHINE_EVENT, (e: Event) => {
    const { type } = (e as CustomEvent).detail || {};
    if (type === "status" && live && streamState.onMachine) followMachine();
  });

  window.addEventListener("keydown", e => {
    const tab = document.getElementById("tab-sim");
    if (!tab || !tab.classList.contains("active")) return;
    const target = e.target as HTMLElement;
    if (target && (target.tagName === "INPUT" || target.tagName === "SELECT" || target.tagName === "TEXTAREA")) return;
    if (!prog) return;
    if (editing && editKey(e)) { e.preventDefault(); return; }
    if (e.key === "Escape" && view.measuring) { setMeasure(false); e.preventDefault(); return; }
    if (e.key === " ") { togglePlay(); e.preventDefault(); }
    else if (e.key === "Home") { seek(0); e.preventDefault(); }
    else if (e.key === "End") { seek(prog.totalTime); e.preventDefault(); }
    else if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
      const cur = positionAt(prog, simTime).i;
      const ni = Math.max(0, Math.min(prog.n - 1, cur + (e.key === "ArrowRight" ? 1 : -1)));
      playing = false;
      seek(prog.t0[ni] + prog.dur[ni]);
      e.preventDefault();
    }
  });

  window.addEventListener("cnc-language-changed", () => { renderCodeList(); updateInfo(); updateUI(); updateJobState(); updateEditUI(); updateCarveUI(true); });
  window.addEventListener("cnc-redraw", () => { const b = bedSizeMm(); view.setBed(b.w, b.h); });

  const b = bedSizeMm();
  view.setBed(b.w, b.h);
  updateInfo();
  updateUI();
  updateJobState();
  updateEditUI();
  updateCarveUI(true);
  nextTick();
}

/**
 * G-Code einlesen; Drehachse: Bahnen um das runde Teil wickeln (rotarySim.ts) –
 * G-Code mit A-Achse immer, die Zeichnung (noch nicht umgerechnet) wenn die Drehachse an ist
 */
function parseSim(lines: string[], src: Source = source): SimProgram {
  // sofort gelesen: ein noch laufendes Lesen im Hintergrund ist damit überholt
  loadSeq++;
  preparing = false;
  return finishSim(parseGcodeProgram(lines, { motion: motionLimits() }), src);
}

/** Gelesenes Programm für die Anzeige fertig machen (Drehachse: wickeln) */
function finishSim(p: SimProgram, src: Source): SimProgram {
  const R = refRadius(rotary);
  if (!(R > 0)) return p;
  // Rollen-Drehachse (Laser): A dreht die Rolle, das Teil dreht im Verhältnis der Durchmesser
  const o = { along: rotary.along, reverse: rotary.reverse, stock: rotary };
  if (p.a0) return wrapChecked(p, R, "a", { ...o, aScale: rotary.kind === "roller" && isLaser() && rotary.shape === "round" ? rotary.rollerDia / rotary.diameter : 1 });
  if (src === "design" && rotary.on && !isPlasma() && !isLathe()) return wrapChecked(p, R, "surface", o);
  return p;
}

/**
 * Wickeln: nur noch Rust (rotarysim.rs als WebAssembly); das Fenster baut das Programm aus seinen Listen. Scheitert Rust,
 * wird das Programm flach gezeigt und die Konsole sagt es
 */
function wrapChecked(p: SimProgram, R: number, mode: "surface" | "a", o: WrapSimOpts): SimProgram {
  const r = wrapFromRust(p, R, mode, o);
  if (r) return r;
  console.warn("rotary simulation: Rust (WebAssembly) could not wrap the program – shown flat");
  return p;
}

/**
 * Neues Programm anzeigen. Große Programme (ab WORKER_MIN_LINES Zeilen) werden im Hintergrund gelesen:
 * bis dahin gibt es kein Programm (Live-Anzeige und Tasten warten) und die Anzeige sagt „wird vorbereitet“.
 */
export function setSimProgram(lines: string[], name: string, src: Source) {
  if (lines.length < WORKER_MIN_LINES) { showSimProgram(parseSim(lines, src), name, src); return; }
  const seq = ++loadSeq;
  preparing = true;
  prog = null;
  source = src;
  label = name;
  playing = false;
  started = false;
  live = false;
  view.live = false;
  hiLine = -1;
  if (!keepViewOnce) view.setProgram(null);
  rebuildCarve(false);
  updateInfo();
  updateUI();
  updateJobState();
  updateEditUI();
  renderCodeList();
  void parseGcodeAsync(lines, { motion: motionLimits() }).then(p => {
    if (seq !== loadSeq) return; // inzwischen etwas anderes geladen
    preparing = false;
    showSimProgram(finishSim(p, src), name, src);
  });
}

function showSimProgram(p: SimProgram, name: string, src: Source) {
  const b = bedSizeMm();
  view.setBed(b.w, b.h);
  slow("sim zones", () => view.setZones(getMachineMode() === "mill" ? zonesFromShapes(appState.shapes) : []));
  prog = p;
  slow("sim stops", () => newStops(p));
  source = src;
  label = name;
  simTime = 0;
  playing = false;
  started = false;
  live = false;
  view.live = false;
  hiLine = -1;
  liveIdx = 0;
  liveAt = 0;
  view.setHighlight(-1);
  thickOverride = 0;
  slow("sim carve start", () => rebuildCarve(false));
  slow("sim paths", () => { if (keepViewOnce) view.replaceProgram(prog!); else view.setProgram(prog!); });
  keepViewOnce = false;
  view.setProgress(-1, 0, 0, 0, 0);
  slow("sim info", () => { updateInfo(); updateUI(); updateJobState(); updateEditUI(); });
  slow("sim code list", () => renderCodeList());
}

/** Warum steht die Simulation? (leer = läuft oder frei gewählt) */
function showStop(s: Stop | null) {
  const el = $("sim-stop-msg");
  el.textContent = s && s.why !== "single" ? t("sim.stop." + s.why, { n: s.line + 1 }) : "";
  if (s && s.why !== "single") scrollCodeTo(s.line, true);
}

function updateFeed() {
  $("sim-feed-val").textContent = `${feedPct} %` + (prog && feedPct !== 100 ? ` → ${fmtTime(scaledTime(prog, feedPct / 100))}` : "");
}

/** Neues Programm: alte Haltepunkte gehören nicht dazu */
function newStops(p: SimProgram) {
  breaks.clear();
  halts = haltsOf(p.lines);
  showStop(null);
  updateFeed();
}

/** Zeitpunkt kurz vor dem Ende einer Bewegung (so bleibt ihre Zeile die aktuelle) */
function moveEnd(i: number): number {
  if (!prog) return 0;
  return Math.max(prog.t0[i], prog.t0[i] + prog.dur[i] - 1e-6);
}

function togglePlay() {
  if (!prog || live) return;
  if (!playing && simTime >= prog.totalTime - 1e-6) simTime = 0;
  showStop(null);
  playing = !playing;
  started = true;
  lastFrame = performance.now();
  applyTime(false);
}

function seek(time: number) {
  if (!prog) return;
  showStop(null);
  started = true;
  simTime = Math.max(0, Math.min(prog.totalTime, time));
  applyTime(true);
}

/** Nächster Durchlauf: flüssig, solange die Simulation sichtbar ist, sonst nur selten nachsehen */
function nextTick() {
  if (document.getElementById("tab-sim")?.classList.contains("active")) requestAnimationFrame(tick);
  else setTimeout(() => tick(performance.now()), 250);
}

function tick(now: number) {
  updateCarveUI();
  latheView?.turn(now, latheOn && (playing || (live && machine.status.state === "Run")));
  if (playing && prog) {
    const dt = Math.min(0.1, (now - lastFrame) / 1000);
    const at = positionAt(prog, simTime).i;
    const to = simTime + dt * speed * (at >= 0 && prog.type[at] !== MOVE_RAPID ? feedPct / 100 : 1);
    const stop = single || breaks.size || (stopAtHalts && halts.length) ? nextStop(prog, simTime, to, { single, breaks, halts: stopAtHalts ? halts : [] }) : null;
    simTime = stop ? stop.time : to;
    if (stop) { playing = false; showStop(stop); }
    if (simTime >= prog.totalTime) { simTime = prog.totalTime; playing = false; }
    applyTime(true, true);
  } else if (live && prog && liveAt && streamState.onMachine && now - liveFrame >= liveFrameGap()) {
    // Ziel = letzte Messung + gemessenes Tempo seit der Messung (höchstens 1 s voraus, nie über die Puffer-Grenze)
    const dt = Math.min(0.25, (now - (liveFrame || now)) / 1000);
    liveFrame = now;
    const run = machine.status.state === "Run";
    const ahead = run ? Math.min(1, ((now - liveAt) / 1000) * liveRate) : 0;
    const target = Math.min(liveT + ahead, timeBeforeLine(prog, liveMaxLine));
    const diff = target - simTime;
    if (Math.abs(diff) > 2) simTime = target;                       // großer Sprung (Start, Fortsetzen): sofort
    else if (Math.abs(diff) > 1e-4) simTime += diff * (1 - Math.exp(-dt / LIVE_EASE));
    else { nextTick(); lastFrame = now; return; }   // steht: nichts neu zeichnen
    applyTime(!editing, true);
  }
  lastFrame = now;
  nextTick();
}

/** Abstand zwischen zwei Live-Bildern: so oft wie möglich, bei großen Programmen (langsames Zeichnen) seltener */
function liveFrameGap(): number {
  return Math.max(0, Math.min(200, view.drawMs * 2 - 16));
}

function applyTime(scrollList: boolean, fromTick = false) {
  if (!prog) return;
  if (!started) { view.setProgress(-1, 0, 0, 0, 0); syncLathe(-1, 0); updateUI(); return; }
  const p = positionAt(prog, simTime);
  view.setProgress(p.i, p.frac, p.x, p.y, p.z);
  syncLathe(p.i, p.frac);
  updateUI();
  // Liste nur neu bauen, wenn sich die Zeile ändert (Abspielen/Live laufen mit voller Bildrate)
  const line = p.i >= 0 ? prog.line[p.i] : 0;
  if (fromTick && line === appliedLine && prog === appliedProg) return;
  appliedLine = line;
  appliedProg = prog;
  if (scrollList) scrollCodeTo(line);
  else renderCodeList();
}
let appliedLine = -1;
let appliedProg: SimProgram | null = null;

/**
 * Werkzeug auf die gemeldete Maschinen-Position setzen: erste Bahn ab liveIdx (bis zur Puffer-Grenze),
 * die durch die Position geht. Passt nichts (z. B. andere Einheit/Versatz), wie früher die Puffer-Grenze zeigen.
 */
function followMachine() {
  if (!prog) return;
  const p = prog;
  const [x, y, z] = machine.status.wpos;
  const hi = Math.min(p.n, firstMoveOfLine(p, liveMaxLine) + 1);
  const lo = Math.max(liveIdx, hi - 20000);
  let best = -1, bestU = 0;
  const tol2 = LIVE_TOL * LIVE_TOL;
  for (let i = lo; i < hi; i++) {
    const ax = p.x0[i], ay = p.y0[i], az = p.z0[i];
    const dx = p.x1[i] - ax, dy = p.y1[i] - ay, dz = p.z1[i] - az;
    const l2 = dx * dx + dy * dy + dz * dz;
    const u = l2 > 1e-12 ? Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy + (z - az) * dz) / l2)) : 0;
    const ex = ax + u * dx - x, ey = ay + u * dy - y, ez = az + u * dz - z;
    if (ex * ex + ey * ey + ez * ez <= tol2) { best = i; bestU = u; break; }
  }
  const now = performance.now();
  if (best >= 0) {
    const t = p.t0[best] + bestU * p.dur[best];
    // Tempo aus zwei Messungen (geglättet); Stillstand (Halt, Werkzeugwechsel) zählt nicht
    const dtReal = (now - liveAt) / 1000;
    if (liveAt && machine.status.state === "Run" && dtReal > 0.05 && dtReal < 2 && t >= liveT) {
      liveRate = Math.max(0.05, Math.min(3, 0.6 * liveRate + 0.4 * ((t - liveT) / dtReal)));
    }
    const first = !liveAt;
    liveIdx = best;
    liveT = t;
    liveAt = now;
    if (first) { simTime = t; applyTime(!editing); }
    // sonst gleitet tick() dorthin
  } else if (!liveAt) {
    simTime = timeBeforeLine(p, liveMaxLine);
    applyTime(!editing);
  }
}

function fmtTime(sec: number): string {
  sec = Math.max(0, Math.round(sec));
  const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60;
  return h ? `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}` : `${m}:${String(s).padStart(2, "0")}`;
}

function updateUI() {
  if (!$) return;
  const has = !!prog && prog.n > 0;
  $("sim-empty").style.display = has ? "none" : "flex";
  $("sim-live").style.display = live ? "block" : "none";
  $("sim-play").textContent = playing ? "⏸" : "▶";
  const total = prog ? prog.totalTime : 0;
  $("sim-time").textContent = `${fmtTime(simTime)} / ${fmtTime(total)}`;
  const slider = $<HTMLInputElement>("sim-slider");
  slider.value = String(total > 0 ? Math.round((simTime / total) * 1000) : 0);
  slider.disabled = !has || live;
  $<HTMLButtonElement>("sim-play").disabled = !has || live;
  $("sim-source").textContent = prog
    ? `${t(source === "job" ? "sim.sourceJob" : source === "example" ? "sim.sourceExample" : "sim.sourceDesign")}: ${label}`
    : t("sim.noProgram");
  if (prog && started) {
    const p = positionAt(prog, simTime);
    $("sim-line-info").textContent = p.i >= 0 ? t("sim.lineOf", { n: prog.line[p.i] + 1, total: prog.lines.length }) : "";
  } else {
    $("sim-line-info").textContent = prog ? t("sim.lines", { n: prog.lines.length }) : "";
  }
}

/** Was an diesem Programm auffällt: nicht nachgebildete Befehle (simNotes.ts) und die Prüfung der Datei (fileCheck.ts) */
function noteText(n: SimNote): string {
  return t("sim.note." + n.kind, { c: n.code }) + (n.count > 1 ? ` (${n.count}×)` : "");
}
const notesLogged = new WeakSet<string[]>();
function updateNotes() {
  const box = $("sim-note-box");
  const notes = prog?.notes ?? [];
  const issues = prog && source === "job" && prog.lines === streamState.loadedLines ? streamState.fileIssues : [];
  box.style.display = notes.length + issues.length ? "flex" : "none";
  if (!prog || !(notes.length + issues.length)) return;
  $("sim-note-title").textContent = t(notes.length ? "sim.noteTitle" : "sim.fileTitle");
  $("sim-note-n").textContent = String(notes.length + issues.length);
  // Nur Befehlsnamen und feste Texte, trotzdem esc(): der G-Code kommt aus fremden Dateien
  $("sim-note-list").innerHTML =
    notes.map(n => `<div class="sim-warn-row" data-wline="${n.line}"><b>${t("sim.warnLine", { n: n.line + 1 })}</b> ${esc(noteText(n))}</div>`).join("") +
    issues.slice(0, 50).map(i => `<div class="sim-warn-row" data-wline="${i.line - 1}"><b>${t("sim.warnLine", { n: i.line })}</b> ${esc(t("fcheck." + i.rule))}</div>`).join("") +
    (issues.length > 50 ? `<div class="sim-muted">… +${issues.length - 50}</div>` : "");
  // einmal je Programm auch in die Konsole: den Reiter sieht nicht jeder an
  if (notes.length && source === "job" && !notesLogged.has(prog.lines)) {
    notesLogged.add(prog.lines);
    log(t("sim.noteLog", { n: notes.length, line: notes[0].line + 1, text: noteText(notes[0]) }));
  }
}

function updateInfo() {
  if (!$) return;
  updateNotes();
  const el = $("sim-info");
  if (!prog) { el.innerHTML = `<div class="sim-muted">${t(preparing ? "sim.preparing" : "sim.noProgram")}</div>`; return; }
  // Drehachse: Maße vor dem Wickeln (wie im G-Code), dazu Durchmesser und Drehbereich
  const rot = prog.rotary;
  const b = rot ? rot.flat : prog.bounds;
  const row = (k: string, v: string) => `<div><span>${k}</span><b>${v}</b></div>`;
  el.innerHTML =
    row(t("sim.estTime"), fmtTime(prog.totalTime)) +
    row(t("sim.timeBasis"), t("sim.timeBasis." + (motionLimits().source || "default"))) +
    row(t("sim.cutLength"), fmtLong(prog.cutLength)) +
    row(t("sim.rapidLength"), fmtLong(prog.rapidLength)) +
    row("X", `${fmtLen(b.minX, 1)} … ${fmtLen(b.maxX, 1)} ${unitName()}`) +
    row("Y", `${fmtLen(b.minY, 1)} … ${fmtLen(b.maxY, 1)} ${unitName()}`) +
    row("Z", `${fmtLen(b.minZ, 2)} … ${fmtLen(b.maxZ, 2)} ${unitName()}`) +
    (rot ? row("⟳", (rot.stock.shape === "round" ? `Ø ${fmtLenU(rot.R * 2, 1)}` : t("rot.shape." + rot.stock.shape)) + " · " + t("sim.rotaryInfo", { a0: Math.round(rot.aMin), a1: Math.round(rot.aMax) })) : "") +
    row(t("sim.moves"), String(prog.n)) +
    `<div class="sim-muted">${t("sim.estNote")}</div>`;
  const bed = bedSizeMm();
  // Drehen: X ist der Radius und Z läuft ins Minus – das Bett der Zeichnung sagt dazu nichts
  if (prog.n && !rot && !isLathe() && (b.minX < -0.01 || b.minY < -0.01 || b.maxX > bed.w + 0.01 || b.maxY > bed.h + 0.01)) {
    el.innerHTML += `<div class="sim-warn">⚠ ${t("sim.outOfBed")}</div>`;
  }
}

function updateJobState() {
  if (!$) return;
  const el = $("sim-job-state");
  const toJob = $<HTMLButtonElement>("sim-to-job");
  toJob.style.display = source === "design" ? "block" : "none";
  // Beispiel: der geladene Job ist ein anderer als das Bild – von hier aus nicht starten (Stopp bleibt immer)
  for (const id of ["sim-job-start", "sim-job-resume"]) $<HTMLButtonElement>(id).disabled = source === "example" && !streamState.isRunning;
  const st = streamState;
  if (st.isRunning) el.textContent = (st.isPaused ? t("sim.jobPaused") : t("sim.jobRunning")) + ` – ${st.currentLine}/${st.totalLines}`;
  else if (st.totalLines) el.textContent = t("sim.jobReady", { n: st.totalLines });
  else el.textContent = t("sim.jobNone");
  if (source === "example" && !st.isRunning) el.textContent = t("sim.exOnly");
}

// ---------------- Material ----------------

/**
 * Fräser je Abschnitt (zwischen Werkzeugwechseln) aus den Kommentaren: CNC Craft schreibt den Namen aus der
 * Werkzeug-Bibliothek hinein; andere CAM-Programme oft „D=6.35“. Ohne Angabe: der vorige bzw. das Standard-Werkzeug.
 */
function carveTools(lines: string[]): (ToolGeom | null)[] {
  const sect = toolSections(lines);
  const count = sect[lines.length] + 1;
  const lib = getTools().map(tl => ({ tl, n: gcAscii(tl.name).toLowerCase().trim() })).filter(x => x.n.length >= 3)
    .sort((a, b) => b.n.length - a.n.length);
  // „Werkzeug: …, Durchmesser 6.0 mm“ (cam.ts) – in jeder eingebauten Sprache
  const dia = ["gc.tool", "gc.toolChange"].flatMap(k => allBuiltinTexts(k)).map(s =>
    new RegExp(gcAscii(s).toLowerCase().replace(/[.*+?^$()|[\]\\]/g, "\\$&").replace(/\{d\}/g, "(\\d+(?:\\.\\d+)?)").replace(/\{\w+\}/g, ".*?")));
  const out: (ToolGeom | null)[] = new Array(count).fill(undefined);
  for (let i = 0; i < lines.length; i++) {
    // der Werkzeugwechsel nennt schon den nächsten Fräser
    const k = sect[i + 1] > sect[i] ? sect[i + 1] : sect[i];
    if (out[k] !== undefined) continue;
    const m = lines[i].match(/\(([^)]*)\)|;(.*)$/);
    if (!m) continue;
    const txt = (m[1] ?? m[2] ?? "").toLowerCase();
    const hit = lib.find(x => txt.includes(x.n));
    if (hit) { out[k] = hit.tl; continue; }
    const d = txt.match(/\bd\s*=\s*(\d+(?:\.\d+)?)/) || dia.map(r => txt.match(r)).find(Boolean);
    if (d && parseFloat(d[1]) > 0) {
      const dia = parseFloat(d[1]);
      const type = /ball/.test(txt) ? "ball" : /chamfer|v-?bit|engrav|spot/.test(txt) ? "vbit" : /drill/.test(txt) ? "drill" : "endmill";
      out[k] = { type, diameter: dia, shankDia: dia, fluteLen: Math.max(3, dia * 3), length: Math.max(38, dia * 8), flutes: 2, helix: "up", angle: type === "drill" ? 118 : 90, tipDia: 0, cornerR: 0 };
    }
  }
  const def = activeTool || getTools()[0] || null;
  for (let k = 0; k < count; k++) if (out[k] === undefined) out[k] = k > 0 ? out[k - 1] : def;
  return out;
}

/**
 * Materialdicke ohne Angabe: Fährt der Fräser auf der tiefsten Ebene nur schmale Bahnen (Ausschneiden), ist das die
 * Unterseite – Durchschnitte bleiben offen. Räumt er dort eine Fläche aus (Tasche) oder erreicht sie nur schräg
 * (3D-Fläche), bleibt etwas Boden darunter, damit keine falschen Löcher entstehen.
 */
function autoThickness(p: SimProgram, dia: number): number {
  let deep = -p.cutMinZ, low = 0;
  let len = 0, x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity, flat = 0, sloped = 0;
  for (let i = 0; i < p.n; i++) {
    if (p.type[i] !== MOVE_CUT) continue;
    low = Math.max(low, -p.z1[i]);
    const l = Math.hypot(p.x1[i] - p.x0[i], p.y1[i] - p.y0[i]);
    if (Math.abs(p.z1[i] - p.z0[i]) > 0.01) sloped += l; else flat += l;
    if (Math.abs(p.z0[i] - p.cutMinZ) > 0.01 || Math.abs(p.z1[i] - p.cutMinZ) > 0.01) continue;
    len += l;
    x0 = Math.min(x0, p.x0[i], p.x1[i]); x1 = Math.max(x1, p.x0[i], p.x1[i]);
    y0 = Math.min(y0, p.y0[i], p.y1[i]); y1 = Math.max(y1, p.y0[i], p.y1[i]);
  }
  // schräge Bahnen (senkrechte Bögen, 3D-Fläche) gehen tiefer, als die waagerechten zeigen
  if (sloped >= flat) deep = Math.max(deep, low);
  // Anteil der Fläche, den die Bahnen auf der tiefsten Ebene überstreichen
  const area = (x1 - x0 + dia) * (y1 - y0 + dia);
  // meist schräge Bahnen = 3D-Fläche
  const through = sloped < flat && len >= 4 * dia && (len * dia) / area < 0.6;
  const t = through ? deep : deep + Math.max(1, deep * 0.2);
  return Math.max(1, Math.round(t * 100) / 100);
}

/** Drehbank: Drehteil mit Futter und Meißel in 3D (lathe/latheView.ts) statt der Bahnen */
let latheView: LatheView | null = null;
let latheOn = false;
/** so viele Fahrten rechnet die Drehansicht höchstens (danach nur Bahnen) */
const LATHE_MAX = 20000;
function rebuildLathe() {
  const cv = $<HTMLCanvasElement>("sim-lathe");
  latheOn = false;
  if (isLathe() && prog && prog.n && prog.n <= LATHE_MAX) {
    latheView ??= new LatheView(cv);
    if (latheView.ok) {
      const same = latheProg === prog;
      latheProg = prog;
      latheView.setScene(latheScene(latheSettings, movesFromProgram(prog, xFactor(latheSettings), latheTools, MOVE_RAPID)), same);
      latheOn = true;
      const p = started ? positionAt(prog, simTime) : null;
      latheView.setProgress(p ? p.i : -1, p ? p.frac : 0);
    }
  } else if (latheView) { latheView.setScene(null); latheProg = null; }
  showLathe();
}
let latheProg: SimProgram | null = null;
function showLathe() {
  const on = latheOn && showMaterial;
  $("sim-lathe").style.display = on ? "block" : "none";
  $("sim-lathe-row").style.display = on ? "" : "none";
  $("sim-measure").style.display = on ? "none" : "";
}
function syncLathe(i: number, frac: number) { if (latheOn && showMaterial) latheView?.setProgress(i < 0 && live ? 0 : i, frac); }

/** Materialabtrag für das aktuelle Programm neu aufsetzen (Fräse, Laser, Plasma – auch um die Drehachse) */
/** Läuft gerade ein Job an der echten Maschine (und die Simulation zeigt ihn)? */
function jobOnMachine(): boolean {
  return live && streamState.onMachine;
}
/** Programm, zu dem der aktuelle Materialabtrag gehört */
let carveProg: SimProgram | null = null;

/** beim Entwickeln eine Zeile im Terminal (Spuren, wenn das Fenster hängt) */
function devNote(text: string) {
  if (!importInApp() || !(import.meta as any).env?.DEV) return;
  void import("@tauri-apps/api/core").then(({ invoke }) => invoke("dev_log", { text })).catch(() => {});
}

/**
 * Beim Entwickeln: merkt, wenn das Fenster länger als 0,3 s nicht zum Zeichnen kam (es „hängt“), und schreibt ins
 * Terminal, wie lange und ob dabei ein Job lief – Spur für Hänger wie am 30.11. (nur sichtbares Fenster).
 */
function watchFrames() {
  if (!importInApp() || !(import.meta as any).env?.DEV) return;
  let last = performance.now();
  const step = (now: number) => {
    const gap = now - last;
    if (gap > 300 && document.visibilityState === "visible")
      devNote(`window: no frame for ${Math.round(gap)} ms${streamState.isRunning ? " – a job was running" : ""}${live ? ", simulation following it" : ""}`);
    last = now;
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

function rebuildCarve(sync = true) {
  if (!view) return;
  // Während eines Jobs an der Maschine: nur neu aufbauen, wenn sich das Programm geändert hat. Andere Anlässe (Rohteil,
  // Plasma-/Laser-Einstellungen, Abgleich der Bibliotheken …) ändern den laufenden Job nicht – ein Neuaufbau hieße alles
  // von vorn rechnen (bei Andreas mehrmals je Minute mitten im Plasma-Job, das Fenster hing, 30.11.)
  if (jobOnMachine() && view.material && carveProg === prog) {
    devNote(`simulation: rebuild skipped during a job – ${(new Error().stack || "").split("\n").slice(2, 4).map(l => l.trim()).join(" < ")}`);
    return;
  }
  if (live) devNote(`simulation: material rebuilt during a job – ${(new Error().stack || "").split("\n").slice(2, 4).map(l => l.trim()).join(" < ")}`);
  carveProg = prog;
  let c: LiveCarve | null = null;
  const lathe = isLathe(); // Drehen hat seine eigene 3D-Ansicht
  rebuildLathe();
  const kind: CarveKind = isLaser() ? "laser" : isPlasma() ? "plasma" : "mill";
  if (prog && !lathe) {
    const st = getStock();
    let tools: (ToolGeom | null)[] = [], auto: number;
    if (kind === "mill") {
      tools = carveTools(prog.lines);
      auto = prog.rotary ? prog.rotary.R : autoThickness(prog, Math.max(0.1, ...tools.map(x => x?.diameter || 3)));
      // Zweiseitig fräsen: die Dicke des Rohteils ist bekannt. Gezeigt wird die Seite auf einem frischen Rohteil –
      // was die andere Seite von unten schon weggenommen hat, ist hier nicht zu sehen
      const two = prog.rotary ? null : activeSetup();
      if (two) auto = two.thickness;
      // Rohteil-Dicke eingetragen: genau die zeigen
      else if (!prog.rotary && st.thick > 0) auto = st.thick;
      // Zwiebelhaut: das Programm nennt die Materialdicke, von der aus die Haut zählt – sonst sähe der tiefste Gang
      // wie die Unterseite aus und die Haut wäre nicht zu sehen
      else if (!prog.rotary) { const sk = skinInfo(prog.lines); if (sk) auto = Math.max(auto, sk.stock); }
    } else if (kind === "laser") auto = st.thick || activeLayer?.thickness || 3;
    else auto = st.thick || activeCut?.thickness || 2;
    const o: LiveCarveOptions = {
      kind, tools, thickness: thickOverride || auto, stock: { x: st.x, y: st.y, w: st.w, h: st.h },
      sMax: laserSettings.sMax, kerf: activeCut?.kerf || 1.5
    };
    c = LiveCarve.create(prog, o);
    const inp = $<HTMLInputElement>("sim-thick");
    inp.placeholder = String(auto);
    if (!thickOverride) inp.value = "";
  }
  if (view.material && view.material !== c) view.material.setRemote(null); // alte Rust-Sitzung schließen
  view.material = c;
  view.rollerDia = prog?.rotary && isLaser() && rotary.kind === "roller" ? rotary.rollerDia : null;
  view.materialFailed = false;
  setLook();
  carveShown = -1;
  if (sync) view.syncMaterial();
  view.invalidate();
  updateCarveUI(true);
}

/** Aussehen: gewählte Material-Ansicht, sonst Birke (Laser/Fräse) bzw. Stahlblech (Plasma) */
function setLook() {
  const m = materialView();
  view.materialLook = isPlasma()
    ? (m && m.group === "metal" ? m : materialById("steel")!)
    : m ?? materialById("birch")!;
}

const WARN_KEYS: Record<WarnKind, string> = {
  rapid: "sim.warn.rapid", spindleOff: "sim.warn.spindleOff", shank: "sim.warn.shank", holder: "sim.warn.holder"
};

/** Knöpfe, Fortschritt und Warnungen des Materials (jedes Bild – baut nur bei Änderungen neu) */
function updateCarveUI(force = false) {
  if (!$ || !view) return;
  const c = view.material;
  const can = !!c && !view.materialFailed;
  const on = can && view.showMaterial;
  if (latheOn) {
    if (!force) return;
    $("sim-mat-seg").style.display = "flex";
    $("sim-machine-row").style.display = "none";
    $("sim-thick-row").style.display = "none";
    $("sim-mat-on").classList.toggle("active", showMaterial);
    $("sim-mat-off").classList.toggle("active", !showMaterial);
    $("sim-legend-paths").style.display = showMaterial ? "none" : "flex";
    $("sim-legend-mat").style.display = showMaterial ? "flex" : "none";
    $("sim-legend-mat").textContent = "🔩 " + t("sim.latheStock", { d: latheSettings.job.stockD, l: latheSettings.job.stickOut });
    $("sim-carve-busy").style.display = "none";
    showLathe();
    if (showMaterial) { const p = started && prog ? positionAt(prog, simTime) : null; syncLathe(p ? p.i : -1, p ? p.frac : 0); }
    const warn = showMaterial ? latheView!.warnings : [];
    $("sim-warn-box").style.display = warn.length ? "flex" : "none";
    if (warn.length) {
      $("sim-warn-n").textContent = String(warn.length);
      $("sim-warn-list").innerHTML = warn.map(l => `<div class="sim-warn-row" data-wline="${l}"><b>${t("sim.warnLine", { n: l + 1 })}</b> ${t("sim.warn.rapid")}</div>`).join("");
    }
    carveShown = -1;
    return;
  }
  if (force) {
    $("sim-mat-seg").style.display = can ? "flex" : "none";
    $("sim-thick-row").style.display = on && !(c!.cyl && c!.kind === "mill") ? "flex" : "none";
    $("sim-machine-row").style.display = on ? "" : "none";
    $("sim-mat-on").classList.toggle("active", on);
    $("sim-mat-off").classList.toggle("active", can && !on);
    $("sim-legend-paths").style.display = on ? "none" : "flex";
    const lm = $("sim-legend-mat");
    lm.style.display = on ? "flex" : "none";
    if (c) lm.textContent = (c.kind === "plasma" ? "▦ " : "🪵 ") + (c.cyl
      ? c.cyl.stock.shape === "round" ? t("sim.stockCyl", { d: (c.cyl.R * 2).toFixed(1), l: (c.nx * c.cell).toFixed(0) })
        : t("sim.stockBody", { name: t("rot.shape." + c.cyl.stock.shape), l: (c.nx * c.cell).toFixed(0) })
      : t("sim.stockSize", { w: (c.nx * c.cell).toFixed(0), h: (c.ny * c.cell).toFixed(0), t: c.T.toFixed(1) }));
    if (view.materialFailed && view.showMaterial && !glWarned) { glWarned = true; log(t("sim.noGlMaterial")); }
  }
  const busy = $("sim-carve-busy");
  const showBusy = on && c!.busy && c!.progress < 0.995;
  busy.style.display = showBusy ? "block" : "none";
  if (showBusy) busy.textContent = t("sim.carving", { p: Math.round(c!.progress * 100) });
  // Warnungen
  const ver = on ? c!.warnVersion : -2;
  if (!force && ver === carveShown) return;
  carveShown = ver;
  const box = $("sim-warn-box");
  const list = on ? c!.warnings : [];
  box.style.display = list.length ? "flex" : "none";
  if (!list.length) return;
  $("sim-warn-n").textContent = String(list.length);
  $("sim-warn-list").innerHTML = list.slice(0, 200).map(w =>
    `<div class="sim-warn-row" data-wline="${w.line}"><b>${t("sim.warnLine", { n: w.line + 1 })}</b> ${t(WARN_KEYS[w.kind])}</div>`).join("")
    + (list.length > 200 ? `<div class="sim-muted">… +${list.length - 200}</div>` : "");
}

// ---------------- G-Code-Liste ----------------

let listLine = -1;

/** Zeile auswählen und ihre Bahn hervorheben (-1 = nichts) */
function selectLine(line: number) {
  hiLine = line;
  view.setHighlight(line);
  if (editing) { selLine = line; updateEditUI(); }
}

/**
 * Sehr lange Programme: eine Liste mit Zeilen × 18 Pixeln wäre höher, als die Webansicht erlaubt (WebKit: 2²⁵ Pixel ≈
 * 1,86 Millionen Zeilen) – darüber ginge das Scrollen nicht weiter. Dann ist die Liste höchstens LIST_MAX_H hoch, und die
 * Scroll-Lage wird auf die Zeilen umgerechnet (Zeilen stehen relativ zur sichtbaren Stelle).
 */
const LIST_MAX_H = 8_000_000;
function listGeom(n: number, code: HTMLElement) {
  const full = n * ROW_H, h = Math.min(full, LIST_MAX_H), view = code.clientHeight;
  const maxScroll = Math.max(1, h - view), maxLine = Math.max(0, n - view / ROW_H);
  return { h, scaled: full > h, maxScroll, maxLine };
}
/** Zeile (mit Bruchteil) am oberen Rand der Liste */
function topLineOf(n: number, code: HTMLElement): number {
  const g = listGeom(n, code);
  return g.scaled ? (code.scrollTop / g.maxScroll) * g.maxLine : code.scrollTop / ROW_H;
}
/** Scroll-Lage, bei der diese Zeile oben steht */
function scrollForLine(n: number, code: HTMLElement, line: number): number {
  const g = listGeom(n, code);
  return g.scaled ? (Math.max(0, Math.min(g.maxLine, line)) / Math.max(1, g.maxLine)) * g.maxScroll : Math.max(0, line * ROW_H);
}

function scrollCodeTo(line: number, pickOnly = false) {
  if (!pickOnly) listLine = line;
  const code = $("sim-code");
  const n = prog ? (editing ? draft : prog.lines).length : 0;
  const rel = (line - topLineOf(n, code)) * ROW_H;   // Lage der Zeile im sichtbaren Ausschnitt
  if (rel < ROW_H * 2 || rel > code.clientHeight - ROW_H * 3) {
    code.scrollTop = scrollForLine(n, code, line - code.clientHeight / 2 / ROW_H);
  }
  renderCodeList();
}

function renderCodeList() {
  if (!$) return;
  const code = $("sim-code");
  const inner = $("sim-code-inner");
  if (!prog) { inner.style.height = "0px"; inner.innerHTML = ""; return; }
  const lines = editing ? draft : prog.lines;
  const n = lines.length;
  const g = listGeom(n, code);
  inner.style.height = `${g.h}px`;
  const top = topLineOf(n, code);
  // Lage einer Zeile in der Liste: normal i × 18; bei sehr langen Programmen relativ zur sichtbaren Stelle
  const rowTop = (i: number) => (g.scaled ? code.scrollTop + (i - top) * ROW_H : i * ROW_H);
  const first = Math.max(0, Math.floor(top) - 5);
  const last = Math.min(n, first + Math.ceil(code.clientHeight / ROW_H) + 10);
  const cur = started ? listLine : -1;
  const floor = editing ? editFloor() : 0;
  let html = "";
  for (let i = first; i < last; i++) {
    const cls = (i === cur ? " cur" : "") + (started && i < cur ? " done" : "") + (i === hiLine ? " hi" : "") + (i < floor ? " locked" : "");
    if (i === edRow && edInput) {
      html += `<div class="sim-row edit${cls}" data-line="${i}" style="top:${rowTop(i)}px"><span>${i + 1}</span><i id="sim-ed-slot"></i></div>`;
      continue;
    }
    // G-Code aus Dateien ist fremder Text -> lineHtml maskiert jedes Stück
    const txt = lineHtml(lines[i], refTip);
    html += `<div class="sim-row${cls}" data-line="${i}" style="top:${rowTop(i)}px"><span class="sim-ln${breaks.has(i) ? " bp" : ""}">${i < floor ? "🔒" : i + 1}</span>${txt || "&nbsp;"}</div>`;
  }
  // offenes Eingabefeld beim Neuaufbau behalten (Fokus und Cursor bleiben)
  const focused = !!edInput && document.activeElement === edInput;
  const caret = edInput ? edInput.selectionStart : null;
  rerendering = true;
  inner.innerHTML = html;
  const slot = inner.querySelector("#sim-ed-slot");
  if (slot && edInput) {
    slot.replaceWith(edInput);
    if (focused) { edInput.focus(); if (caret !== null) edInput.setSelectionRange(caret, caret); }
  }
  rerendering = false;
}

// ---------------- G-Code bearbeiten ----------------

function isLiveJob(): boolean {
  return source === "job" && streamState.isRunning;
}

/** erste änderbare Zeile (laufender Job: alles davor ist gesendet oder zu nah dran) */
function editFloor(): number {
  if (!editLive) return 0;
  const f = liveEditFloor();
  return f === null ? Infinity : f;
}

function enterEdit() {
  if (!prog || editing) return;
  if (isLiveJob() && liveEditFloor() === null) { showEditMsg(t("sim.ed.err.unsupported")); log(t("sim.ed.err.unsupported")); return; }
  playing = false;
  editing = true;
  editLive = isLiveJob();
  editBase = prog.lines;
  draft = prog.lines.slice();
  undoStack = [];
  redoStack = [];
  selLine = hiLine >= 0 ? hiLine : (started ? listLine : -1);
  showEditMsg("");
  updateEditUI();
  renderCodeList();
}

/** Bearbeitung beenden; discard = Änderungen verwerfen (Anzeige zurück auf den Ausgangstext) */
function leaveEdit(discard: boolean) {
  if (!editing) return;
  const changed = draft !== editBase && (draft.length !== editBase.length || draft.some((l, i) => l !== editBase[i]));
  closeEdit();
  if (discard && changed && prog) {
    prog = parseSim(editBase);
    halts = haltsOf(editBase);
    view.replaceProgram(prog);
    rebuildCarve();
    if (source === "job" && streamState.isRunning) simTime = timeBeforeLine(prog, streamState.currentLine);
    updateInfo();
    applyTime(false);
  }
  updateEditUI();
  renderCodeList();
}

function closeEdit() {
  editing = false;
  editLive = false;
  edRow = -1;
  edInput = null;
  undoStack = [];
  redoStack = [];
}

/** neuen Entwurf übernehmen (mit Rückgängig), neu einlesen und zeichnen */
function change(next: string[], sel = selLine) {
  undoStack.push(draft);
  if (undoStack.length > 200) undoStack.shift();
  redoStack = [];
  setDraft(next, sel);
}

function setDraft(next: string[], sel: number) {
  draft = next;
  breaks.clear(); // Zeilen verschieben sich beim Bearbeiten
  selLine = Math.min(sel, next.length - 1);
  hiLine = selLine;
  prog = parseSim(draft);
  halts = haltsOf(draft);
  view.replaceProgram(prog);
  rebuildCarve();
  view.setHighlight(hiLine);
  simTime = Math.min(simTime, prog.totalTime);
  updateInfo();
  applyTime(false);
  showEditMsg("");
  updateEditUI();
}

function undo() {
  if (!editing || !undoStack.length) return;
  closeInput(false);
  const prev = undoStack.pop()!;
  // gesperrte Zeilen dürfen auch durch Rückgängig nicht zurückkommen
  if (firstDiff(prev, draft) < editFloor()) { undoStack.push(prev); showEditMsg(t("sim.ed.err.locked")); return; }
  redoStack.push(draft);
  setDraft(prev, Math.min(selLine, prev.length - 1));
}

function redo() {
  if (!editing || !redoStack.length) return;
  closeInput(false);
  const next = redoStack.pop()!;
  if (firstDiff(next, draft) < editFloor()) { redoStack.push(next); showEditMsg(t("sim.ed.err.locked")); return; }
  undoStack.push(draft);
  setDraft(next, Math.min(selLine, next.length - 1));
}

function firstDiff(a: string[], b: string[]): number {
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  return i === a.length && i === b.length ? Infinity : i;
}

function lockedMsg(line: number): boolean {
  if (line >= editFloor()) return false;
  showEditMsg(t("sim.ed.err.locked"));
  return true;
}

function deleteSelected() {
  if (!editing || selLine < 0 || selLine >= draft.length || lockedMsg(selLine)) return;
  closeInput(false);
  const next = draft.slice();
  next.splice(selLine, 1);
  change(next, Math.min(selLine, next.length - 1));
  renderCodeList();
}

/** Zeile nach der ausgewählten einfügen (ohne Auswahl: am Ende) */
function insertLine(kind: string) {
  if (!editing) return;
  closeInput(true);
  const at = selLine >= 0 ? selLine + 1 : draft.length;
  if (lockedMsg(at)) return;
  const sn = kind.startsWith("sn:") ? SNIPPETS.find(x => x.id === kind.slice(3)) : null;
  if (sn) {
    const all = draft.slice();
    all.splice(at, 0, ...sn.lines);
    change(all, at);
    scrollCodeTo(at, true);
    return;
  }
  const text = kind === "M0" ? `M0 (${ascii(tMm("sim.ed.insPause"))})` : kind === "G4" ? "G4 P1" : kind === "F" ? "F" + guessFeed(at) : "";
  const next = draft.slice();
  next.splice(at, 0, text);
  change(next, at);
  if (kind === "blank" || kind === "F") openInput(at);
  else scrollCodeTo(at, true);
}

/** Vorschub an dieser Stelle (letztes F davor) – als Vorschlag zum Ändern */
function guessFeed(at: number): number {
  for (let i = at - 1; i >= 0; i--) {
    const m = /F\s*([\d.]+)/i.exec(draft[i].replace(/\([^)]*\)/g, "").replace(/;.*$/, ""));
    if (m) return Math.round(parseFloat(m[1]));
  }
  return 1000;
}

/** Klammern/Zeilenumbrüche aus übersetzten Texten raus (G-Code-Kommentar) */
function ascii(s: string): string {
  return s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^\x20-\x7e]/g, "").replace(/[()]/g, "").trim();
}

function openInput(line: number) {
  if (!editing || line < 0 || line >= draft.length) return;
  if (lockedMsg(line)) return;
  closeInput(true);
  selLine = line;
  hiLine = line;
  view.setHighlight(line);
  const inp = document.createElement("input");
  inp.className = "sim-ed-input";
  inp.value = draft[line];
  inp.spellcheck = false;
  inp.addEventListener("keydown", e => {
    if (e.key === "Enter") { closeInput(true); e.preventDefault(); }
    else if (e.key === "Escape") { closeInput(false); e.preventDefault(); }
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const to = line + (e.key === "ArrowDown" ? 1 : -1);
      closeInput(true);
      if (to >= 0 && to < draft.length) openInput(to);
      e.preventDefault();
    }
    e.stopPropagation();
  });
  inp.addEventListener("blur", () => { if (!rerendering && edInput === inp) closeInput(true); });
  edInput = inp;
  edRow = line;
  scrollCodeTo(line, true);
  inp.focus();
  inp.setSelectionRange(inp.value.length, inp.value.length);
  updateEditUI();
}

/** Eingabefeld schließen; commit = Text übernehmen (leer = Zeile löschen) */
function closeInput(commit: boolean) {
  const inp = edInput, row = edRow;
  if (!inp) return;
  edInput = null;
  edRow = -1;
  if (commit && row >= 0 && row < draft.length && row >= editFloor()) {
    const v = inp.value.replace(/[\r\n]+/g, " ").trim();
    if (v !== draft[row]) {
      const next = draft.slice();
      if (v) next[row] = v; else next.splice(row, 1);
      change(next, Math.min(row, next.length - 1));
      if (editLive && /^F\s*[\d.]+$/i.test(v)) showEditMsg(t("sim.ed.feedHint"));
    } else if (!v) {
      // neu eingefügte, leer gelassene Zeile wieder weg
      const next = draft.slice();
      next.splice(row, 1);
      change(next, Math.min(row, next.length - 1));
    }
  }
  renderCodeList();
}

/** Tasten im Bearbeiten-Modus (Liste hat den Fokus, kein Eingabefeld). true = verarbeitet */
function editKey(e: KeyboardEvent): boolean {
  const mod = e.ctrlKey || e.metaKey;
  if (mod && e.key.toLowerCase() === "z") { if (e.shiftKey) redo(); else undo(); return true; }
  if (mod && e.key.toLowerCase() === "y") { redo(); return true; }
  if (e.key === "Delete" || e.key === "Backspace") { deleteSelected(); return true; }
  if (e.key === "Enter") { if (selLine >= 0) openInput(selLine); return true; }
  if (e.key === "Escape") { leaveEdit(true); return true; }
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    const to = Math.max(0, Math.min(draft.length - 1, selLine + (e.key === "ArrowDown" ? 1 : -1)));
    selectLine(to);
    scrollCodeTo(to, true);
    return true;
  }
  return false;
}

async function applyEdit() {
  if (!editing || !prog) return;
  closeInput(true);
  const lines = draft;
  if (editLive && isLiveJob()) {
    const d = firstDiff(lines, editBase);
    if (d === Infinity) { leaveEdit(false); return; }
    if (!window.confirm(t("sim.ed.confirmLive", { n: d + 1 }))) return;
    const err = await patchRunningJob(lines);
    if (err) {
      const key = "sim.ed.err." + err.replace(/\s+/g, "");
      const msg = t(key) !== key ? t(key) : t("sim.ed.err.other", { e: err });
      showEditMsg(msg);
      log(msg);
      return;
    }
    log(t("sim.ed.patched", { n: d + 1 }));
    closeEdit();
    updateEditUI();
    renderCodeList();
    return;
  }
  if (streamState.isRunning) { showEditMsg(t("stream.alreadyRunning")); return; }
  keepViewOnce = true;
  // Beispiel oder Datei: fremder G-Code, mit Prüfung
  if (!loadGcodeFromText(lines.join("\n"), label || t("sim.loadedJob"), log, source === "example" || (source === "job" && streamState.fromFile))) { keepViewOnce = false; return; }
  // cnc-job-loaded hat die Bearbeitung beendet und den neuen Job angezeigt
  log(t("sim.ed.applied"));
}

function showEditMsg(msg: string) {
  if (!$) return;
  const el = $("sim-ed-msg");
  el.textContent = msg;
  el.style.display = msg ? "block" : "none";
  if (msg) $("sim-ed-note").style.display = "flex";
}

function updateEditUI() {
  if (!$) return;
  const has = !!prog;
  const tog = $<HTMLButtonElement>("sim-ed-toggle");
  tog.disabled = !has;
  tog.classList.toggle("active", editing);
  $("sim-ed-bar").style.display = editing ? "flex" : "none";
  const note = $("sim-ed-note");
  const msgShown = !!$("sim-ed-msg").textContent;
  note.style.display = editing || msgShown ? "flex" : "none";
  if (!editing) { $("sim-ed-hint").textContent = ""; $("sim-ed-ov").style.display = "none"; return; }
  $<HTMLButtonElement>("sim-ed-undo").disabled = !undoStack.length;
  $<HTMLButtonElement>("sim-ed-redo").disabled = !redoStack.length;
  const floor = editFloor();
  $<HTMLButtonElement>("sim-ed-del").disabled = selLine < 0 || selLine < floor;
  $<HTMLButtonElement>("sim-ed-change").disabled = selLine < 0 || selLine < floor;
  $<HTMLButtonElement>("sim-ed-apply").disabled = !undoStack.length && firstDiff(draft, editBase) === Infinity;
  const hint = $("sim-ed-hint");
  if (editLive) {
    hint.textContent = floor === Infinity ? t("sim.ed.err.unsupported")
      : floor >= draft.length ? t("sim.ed.liveAllSent") : t("sim.ed.liveLocked", { n: floor });
  } else {
    hint.textContent = t("sim.ed.hint");
  }
  const ov = editLive && streamState.onMachine && machine.connected;
  $("sim-ed-ov").style.display = ov ? "flex" : "none";
  if (ov) {
    $("sim-ed-ovf").textContent = `${machine.status.ov[0]} %`;
    $("sim-ed-ovs").textContent = `${machine.status.ov[2]} %`;
  }
}

/** M0/M1-Zeilen des Programms: nur Rust (WebAssembly); nur aufsteigende Zeilennummern im Programm gelten, sonst keine Halte */
function haltsOf(lines: string[]): number[] {
  const n = lines.length;
  const ok = (r: any) => Array.isArray(r) && r.every((x: unknown, i: number) => Number.isInteger(x) && (x as number) >= 0 && (x as number) < n && (i === 0 || (x as number) > r[i - 1]));
  // das Programm als Text nach Rust (rules.rs halt_lines_of) – eine JSON-Liste aller Zeilen kostete bei großen Programmen
  // gut 0,1 s, in denen das Fenster stand. Gleiche Rechnung, gleiche Antwort
  const fast = rustNowRaw<number[]>("halt_lines_now", new TextEncoder().encode(lines.join("\n")));
  if (fast !== null && ok(fast)) return fast;
  return ruleNow<number[]>(["haltLines", lines], [], ok);
}
