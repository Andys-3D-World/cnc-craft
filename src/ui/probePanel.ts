/**
 * ANTASTEN / WERKZEUGLÄNGE (Reiter "Maschine", nur Fräse mit GRBL/grblHAL)
 *
 *  - Tasterplatte: Platte aufs Werkstück, Klemme an den Fräser → Z fährt langsam runter, bis Kontakt,
 *    dann Z = Plattendicke. Danach etwas hoch.
 *  - Werkzeuglängensensor (fester Platz am Bett): fährt erst hoch, dann zum Sensor (Maschinenkoordinaten),
 *    tastet an und setzt Z so, dass Z = 0 wieder auf der Werkstück-Oberseite liegt:
 *        Z beim Kontakt = Höhe des Messpunkts über dem Bett − Materialstärke
 *    (Z = 0 auf dem Bett statt auf dem Material: Materialstärke 0.)
 *
 * Antasten in zwei Schritten (schnell suchen, 2 mm zurück, langsam genau messen) – in der Software mit Jog-Fahrten
 * und Entprellung statt G38.2 (siehe probeDown: das Arduino-CNC-Shield fängt beim Fahren ständig Störimpulse ein,
 * G38.2 hält bei jedem an). Alle Fahrten RELATIV: das Ziel hängt so nicht an der gemeldeten Werkstück-Position
 * (GRBL schickt den Versatz WCO nur ab und zu, ein veralteter Wert ließ Z nach oben fahren).
 *
 * Wächter (während des ganzen Ablaufs, alle 40 ms):
 *   - Taster meldet Kontakt (Pn:P), die Maschine fährt aber weiter → sofort Halt (!) + Reset
 *     (bei Eilfahrten hoch/zum Sensor reagiert GRBL selbst nicht auf den Taster; oder das Board wertet ihn nicht aus)
 *   - beim Antasten fährt Z nach OBEN statt nach unten → sofort Halt + Reset (Z-Richtung $3 falsch?)
 * Live-Anzeige „Taster: offen / Kontakt“ im Abschnitt – so sieht man vorher, ob das Board den Taster überhaupt sieht.
 *
 * Oberfläche abtasten (Höhenkarte, heightMap.ts): Raster ab der aktuellen Position (vorne links), Punkt für Punkt
 * mit derselben Zwei-Stufen-Messung. Nach jedem Punkt um „Abstand“ hoch, dann relativ zum nächsten Punkt (Schlangenlinie).
 * Vor der Rückfahrt zum ersten Punkt über den höchsten gemessenen Punkt. Beim Senden gleicht machineStream.ts Z aus.
 */
import { t } from "../i18n/i18n";
import { macroRunning } from "../macroRun";
import { machine, MACHINE_EVENT, canCommand } from "../machine";
import { getHeightMap, setHeightMap, setHeightMapEnabled, heightMapEnabled, heightRange, HEIGHTMAP_CHANGED, HeightMap } from "../heightMap";
import { probeSettings, saveProbe, ProbeSettings, LIFT_MAX, setProbeLog, step, settled, guard, startGuard, stopGuard,
  freshStatus, touchAt, touch, liftUp, preLift, sendG90Quiet } from "../probe";
import { initXyProbe, xyProbeHtml } from "./xyProbePanel";
import { toolChangeSettingsHtml, initToolChangeSettings, toolChangeBusy } from "./toolChangeDialog";
import { smallStart } from "../rustSmallPaint";
import { panelHtml } from "./panelTpl";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

const MAP_FEED = 1000;     // Fahrt zwischen den Punkten (mm/min)
const MAP_MAX = 20;        // höchstens 20 × 20 Punkte
const save = (_s: ProbeSettings) => saveProbe();


// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function probePanelHtml(): string {
  return panelHtml("probePanel", t, { xyProbe: xyProbeHtml(), tcSettings: toolChangeSettingsHtml() });
}

/** Ablauf mit Wächter: nie im relativen Modus stehen lassen, nach einem Auslösen den Hinweis */
async function guarded(what: () => Promise<boolean>, log: (s: string) => void) {
  startGuard();
  try { await what(); }
  catch (e) { log(`${t("log.error")} ${e}`); }
  finally {
    stopGuard();
    // nie im relativen Modus stehen lassen (nach einem Reset ist GRBL ohnehin wieder in G90)
    if (machine.connected && machine.status.state !== "Alarm" && !guard.tripped) await sendG90Quiet();
    if (guard.tripped) log(t("pr.unlockHint"));
  }
}

/** Tasterplatte: antasten, Z = Plattendicke, hoch */
async function plateSeq(log: (s: string) => void): Promise<boolean> {
  const s = probeSettings;
  log(t("pr.plateStart"));
  if (!await touch()) return false;
  if (!await step(`G10 L20 P0 Z${s.plate.toFixed(3)}`)) return false;
  await liftUp(true);
  log(t("pr.plateDone", { d: s.plate }));
  return true;
}

/** Werkzeuglängensensor: hoch, zum Sensor, antasten, Z setzen, hoch */
async function sensorSeq(z: number, log: (s: string) => void): Promise<boolean> {
  const s = probeSettings;
  log(t("pr.sensorStart"));
  const lifted = await preLift();
  if (lifted === null) return false;
  log(t("pr.phaseTravel", { x: s.sx, y: s.sy }));
  if (!await step(`G90 G53 G0 X${s.sx.toFixed(3)} Y${s.sy.toFixed(3)}`, 60000)) return false;
  if (!await settled()) return false;
  // vorher hochgefahren → um so viel weiter nach unten suchen
  if (!await touch(lifted)) return false;
  if (!await step(`G10 L20 P0 Z${z.toFixed(3)}`)) return false;
  await liftUp(true);
  log(t("pr.sensorDone", { z: z.toFixed(2) }));
  return true;
}

/** Z relativ hochfahren (away = Taster darf dabei noch geschlossen sein) */
async function up(mm: number, away: boolean): Promise<boolean> {
  if (!(mm > 0.01)) return true;
  guard.away = away;
  try { return await step(`$J=G91 G21 Z${mm.toFixed(3)} F1000`) && await settled(); }
  finally { guard.away = false; }
}
async function moveXY(dx: number, dy: number): Promise<boolean> {
  if (Math.abs(dx) < 1e-4 && Math.abs(dy) < 1e-4) return true;
  return await step(`$J=G91 G21 X${dx.toFixed(3)} Y${dy.toFixed(3)} F${MAP_FEED}`, 60000) && await settled();
}

/** Oberfläche abtasten: Raster ab der aktuellen Position, Schlangenlinie; cancelled() wird vor jedem Punkt gefragt */
async function mapSeq(nx: number, ny: number, dx: number, dy: number, hop: number, cancelled: () => boolean, log: (s: string) => void): Promise<boolean> {
  const s = probeSettings;
  // Lage des ersten Punkts in Werkstück-Koordinaten (zwei frische Berichte, damit der Versatz sicher stimmt)
  await freshStatus(); await freshStatus();
  const ox = machine.status.wpos[0], oy = machine.status.wpos[1];
  log(t("hm.start", { n: nx * ny, x: ox.toFixed(2), y: oy.toFixed(2) }));
  const z = new Array<number>(nx * ny).fill(NaN);
  let ci = 0, cj = 0, k = 0, top = -Infinity;
  for (let j = 0; j < ny; j++) {
    const cols = Array.from({ length: nx }, (_, i) => (j % 2 ? nx - 1 - i : i)); // Schlangenlinie
    for (const i of cols) {
      if (cancelled()) { log(t("hm.cancelled")); await up(Math.max(0, top + hop - machine.status.mpos[2]), false); return false; }
      if (!await moveXY((i - ci) * dx, (j - cj) * dy)) return false;
      ci = i; cj = j; k++;
      // erster Punkt: normaler Suchweg; danach höchstens Abstand + 5 mm (die Oberfläche liegt ja ungefähr gleich hoch)
      const zc = await touchAt(k === 1 ? Math.max(1, s.travel) : hop + 5, true);
      if (zc === null) { log(t("hm.failedAt", { k, x: (ox + i * dx).toFixed(1), y: (oy + j * dy).toFixed(1) })); await up(hop, true); return false; }
      if (k === 1 && s.mzero && !await step("G10 L20 P0 Z0")) return false;
      z[j * nx + i] = zc;
      top = Math.max(top, zc);
      log(t("hm.point", { k, n: nx * ny, z: (zc - z[0]).toFixed(3) }));
      if (!await up(hop, true)) return false;
    }
  }
  // zurück zum ersten Punkt – vorher über den höchsten gemessenen Punkt
  if (!await up(Math.max(0, top + hop - machine.status.mpos[2]), false)) return false;
  if (!await moveXY(-ci * dx, -cj * dy)) return false;
  const m: HeightMap = { x0: ox, y0: oy, dx, dy, nx, ny, z: z.map(v => +(v - z[0]).toFixed(4)), date: new Date().toISOString() };
  setHeightMap(m);
  setHeightMapEnabled(true);
  const r = heightRange(m);
  log(t("hm.done", { n: nx * ny, min: r.min.toFixed(3), max: r.max.toFixed(3) }));
  if (r.max - r.min > hop * 0.8) log(t("hm.bigSpread", { d: (r.max - r.min).toFixed(2) }));
  if (!s.mzero) log(t("hm.zeroHint"));
  return true;
}

/**
 * Mit dem Schalter „Rust“ verbindet src-ui/probew.rs den Abschnitt (Felder, Prüfen, Bestätigen, Knöpfe, Taster-Anzeige,
 * Höhenkarten-Bild). Die Abläufe, die die Maschine fahren (guarded, plateSeq, sensorSeq, mapSeq), bleiben hier –
 * dieselben wie ohne Schalter.
 */
export function initProbePanel(log: (s: string) => void) {
  if (!options.rust2d) { initProbePanelTs(log); return; }
  void loadRustUi().then(ui => {
    if (!ui?.probe_init) { initProbePanelTs(log); return; }
    setProbeLog(log);
    ui.probe_init({
      t, log, machine, MACHINE_EVENT, HEIGHTMAP_CHANGED, LIFT_MAX, MAP_MAX, probeSettings, saveProbe, canCommand, macroRunning, toolChangeBusy,
      initToolChangeSettings, initXyProbe, getHeightMap, setHeightMap, setHeightMapEnabled, heightMapEnabled, heightRange, smallStart,
      confirm: (s: string) => window.confirm(s),
      guarded: (what: () => Promise<boolean>) => guarded(what, log),
      plateSeq: () => plateSeq(log),
      sensorSeq: (z: number) => sensorSeq(z, log),
      mapSeq: (nx: number, ny: number, dx: number, dy: number, hop: number, cancelled: () => boolean) => mapSeq(nx, ny, dx, dy, hop, cancelled, log),
    });
  });
}

export function initProbePanelTs(log: (s: string) => void) {
  const $ = <E extends HTMLElement = HTMLInputElement>(id: string) => document.getElementById(id) as E | null;
  setProbeLog(log);
  const s = probeSettings;
  const fields: [string, keyof ProbeSettings][] = [
    ["pr-plate", "plate"], ["pr-sx", "sx"], ["pr-sy", "sy"], ["pr-sensorh", "sensorH"], ["pr-material", "material"],
    ["pr-travel", "travel"], ["pr-fast", "fast"], ["pr-slow", "slow"], ["pr-lift", "lift"],
    ["pr-mx", "mx"], ["pr-my", "my"], ["pr-mnx", "mnx"], ["pr-mny", "mny"], ["pr-hop", "hop"]
  ];
  const fill = () => fields.forEach(([id, k]) => { const el = $(id); if (el) (el as HTMLInputElement).value = String(s[k]); });
  const result = () => {
    const el = $("pr-result");
    if (el) el.textContent = t("pr.result", { z: (s.sensorH - s.material).toFixed(2) });
  };
  fill(); result();
  fields.forEach(([id, k]) => $(id)?.addEventListener("change", () => {
    const v = parseFloat(($(id) as HTMLInputElement).value);
    if (Number.isFinite(v)) {
      s[k] = k === "lift" ? Math.min(LIFT_MAX, Math.max(0, v)) : v;
      if (k === "lift" && v > LIFT_MAX) log(t("pr.liftMax", { mm: LIFT_MAX }));
      if (k === "sx" || k === "sy") s.sensorSet = 1;
      save(s);
    }
    fill(); result();
  }));
  initToolChangeSettings(log);

  let busy = false;
  const ready = (): boolean => {
    if (!machine.connected) { log(t("conn.connectFirst")); return false; }
    if (machine.protocol !== "grbl") { log(t("pr.grblOnly")); return false; }
    if (busy || toolChangeBusy() || macroRunning() || machine.job.active || !canCommand()) { log(t("sp.jobRunning")); return false; }
    if (machine.status.state === "Alarm") { log(t("m.unlockFirst")); return false; }
    if (machine.status.state !== "Idle") { log(t("m.jogNotIdle", { s: machine.status.state })); return false; }
    // Taster schon ausgelöst (Klemme liegt auf der Platte, Kabel kurzgeschlossen …) → würde sofort „Kontakt“ melden
    if ((machine.status.pins || "").includes("P")) { log(t("pr.alreadyTriggered")); return false; }
    return true;
  };

  const run = async (what: () => Promise<boolean>) => {
    busy = true; refresh();
    try { await guarded(what, log); }
    finally { busy = false; refresh(); }
  };


  // ---- X/Y antasten ----
  const xyRefresh = initXyProbe({ ready, run, busy: () => busy || toolChangeBusy(), log });

  // ---- Tasterplatte ----
  $("pr-plate-go")?.addEventListener("click", () => {
    if (!ready()) return;
    if (!window.confirm(t("pr.plateConfirm", { d: s.plate }))) return;
    run(() => plateSeq(log));
  });

  // ---- Werkzeuglängensensor ----
  $("pr-here")?.addEventListener("click", () => {
    if (!machine.connected) { log(t("conn.connectFirst")); return; }
    s.sx = +machine.status.mpos[0].toFixed(3); s.sy = +machine.status.mpos[1].toFixed(3); s.sensorSet = 1;
    save(s); fill();
    log(t("pr.hereDone", { x: s.sx, y: s.sy }));
  });
  $("pr-sensor-go")?.addEventListener("click", () => {
    if (!ready()) return;
    if (!s.sensorSet) { log(t("pr.sensorNotSet")); return; }
    const z = s.sensorH - s.material;
    if (!window.confirm(t("pr.sensorConfirm", { x: s.sx, y: s.sy, z: z.toFixed(2) }))) return;
    run(() => sensorSeq(z, log));
  });

  // ---- Oberfläche abtasten (Höhenkarte) ----
  let mapRunning = false, mapCancel = false;
  const mzero = $("pr-mzero");
  if (mzero) { mzero.checked = !!s.mzero; mzero.addEventListener("change", () => { s.mzero = mzero.checked ? 1 : 0; save(s); }); }
  $("pr-map-go")?.addEventListener("click", () => {
    if (mapRunning) { mapCancel = true; log(t("hm.cancelling")); return; }
    if (!ready()) return;
    const nx = Math.round(s.mnx), ny = Math.round(s.mny);
    const hop = Math.min(LIFT_MAX, Math.max(1, s.hop));
    if (!(nx >= 2 && ny >= 2 && nx <= MAP_MAX && ny <= MAP_MAX && s.mx > 0 && s.my > 0 && s.mx <= 2000 && s.my <= 2000)) {
      log(t("hm.badInput", { max: MAP_MAX })); return;
    }
    if (!window.confirm(t("hm.confirm", { n: nx * ny, w: s.mx, h: s.my, hop }))) return;
    const dx = s.mx / (nx - 1), dy = s.my / (ny - 1);
    mapCancel = false; mapRunning = true;
    run(() => mapSeq(nx, ny, dx, dy, hop, () => mapCancel, log)).finally(() => { mapRunning = false; refresh(); });
  });
  $("pr-map-use")?.addEventListener("change", () => setHeightMapEnabled(($("pr-map-use") as HTMLInputElement).checked));
  $("pr-map-clear")?.addEventListener("click", () => {
    if (!getHeightMap() || !window.confirm(t("hm.clearConfirm"))) return;
    setHeightMap(null);
  });
  /** Anzeige: Größe, Höhen und eine kleine Farbkarte (blau = tief, rot = hoch) */
  const showMap = () => {
    const m = getHeightMap(), info = $("pr-map-info"), use = $("pr-map-use"), cv = $<HTMLCanvasElement>("pr-map-view");
    if (use) { use.checked = heightMapEnabled(); use.disabled = !m; }
    const clr = $<HTMLButtonElement>("pr-map-clear");
    if (clr) clr.disabled = !m;
    if (!info || !cv) return;
    if (!m) { info.textContent = t("hm.none"); cv.style.display = "none"; return; }
    const r = heightRange(m);
    info.textContent = t("hm.info", { nx: m.nx, ny: m.ny, w: ((m.nx - 1) * m.dx).toFixed(0), h: ((m.ny - 1) * m.dy).toFixed(0),
      x: m.x0.toFixed(1), y: m.y0.toFixed(1), min: r.min.toFixed(3), max: r.max.toFixed(3), date: new Date(m.date).toLocaleDateString() });
    cv.style.display = "";
    // Schalter „Rust“: über die gemeinsame Rust-Fläche (rustSmallPaint.ts), sonst wie bisher
    const sm = smallStart(cv, 1, showMap), ctx = sm.ctx;
    const W = cv.width, H = cv.height, span = r.max - r.min || 1;
    const cw = W / m.nx, ch = H / m.ny;
    ctx.clearRect(0, 0, W, H);
    for (let j = 0; j < m.ny; j++) for (let i = 0; i < m.nx; i++) {
      const v = (m.z[j * m.nx + i] - r.min) / span;
      ctx.fillStyle = `hsl(${Math.round(240 - 240 * v)}, 70%, 45%)`;
      ctx.fillRect(i * cw, H - (j + 1) * ch, cw + 0.5, ch + 0.5); // Y nach oben wie auf der Maschine
    }
    sm.end();
  };
  window.addEventListener(HEIGHTMAP_CHANGED, showMap);
  window.addEventListener("cnc-language-changed", showMap);
  showMap();

  // Knöpfe nur, wenn es geht
  function refresh() {
    xyRefresh();
    const ok = machine.connected && machine.protocol === "grbl" && !busy && !toolChangeBusy() && !machine.job.active;
    ["pr-plate-go", "pr-sensor-go"].forEach(id => { const b = $<HTMLButtonElement>(id); if (b) b.disabled = !ok; });
    const go = $<HTMLButtonElement>("pr-map-go");
    if (go) {
      go.disabled = !ok && !mapRunning; // während des Abtastens = Abbrechen
      go.textContent = mapRunning ? "⏹ " + t("hm.stop") : "🗺 " + t("hm.go");
    }
  }
  /** Taster live: offen / Kontakt (aus dem Statusbericht, Pn:P) */
  let liveShown = "";
  const live = () => {
    const el = $("pr-live");
    if (!el) return;
    const st = !machine.connected || machine.protocol !== "grbl" ? "off" : (machine.status.pins || "").includes("P") ? "on" : "open";
    if (st === liveShown) return;
    liveShown = st;
    el.className = "pr-live pr-live-" + st;
    el.textContent = st === "off" ? t("pr.liveOff") : st === "on" ? "● " + t("pr.liveOn") : "○ " + t("pr.liveOpen");
  };
  window.addEventListener(MACHINE_EVENT, (e: Event) => {
    const { type } = (e as CustomEvent).detail || {};
    if (type === "status" || type === "connected" || type === "disconnected" || type === "welcome" || type === "switched") { refresh(); live(); }
  });
  window.addEventListener("cnc-language-changed", () => { liveShown = ""; live(); });
  live();
  refresh();
}
