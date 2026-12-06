/**
 * FESTE SPANNPLÄTZE – Bedienung (Rechnung: places.ts, Speicher: placesStore.ts)
 *
 * Ein Platz merkt sich, wo an der Maschine das Rohteil immer anliegt. „Nullpunkt hierher“ setzt daraus X/Y, es FÄHRT NICHTS,
 * und Z bleibt immer, wie es ist. Nur GRBL-Familie und nur nach der Referenzfahrt: sonst stimmen Maschinen-Koordinaten nicht.
 * Liste, Info-Zeilen und das Fenster „Platz“ sind ein Rust-Teil (src-ui/placesw.rs).
 */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT, sendAndWait } from "../machine";
import { app } from "../editor/editorState";
import { checkpoint } from "../editor/history";
import { viewSide } from "../editor/beds";
import { activeSetup } from "../twoSidedJob";
import { getMachineMode, isLathe, isPlasma, MODE_CHANGED } from "../machineMode";
import { KEEP_MARGIN } from "../keepOut";
import { rotary } from "../rotary";
import { createPolyline, makeRectPoints, MM_TO_PIXEL, newId } from "../shapeTransform";
import { getStock, STOCK_CHANGED } from "../stock";
import { fmtLenU, reportsInches } from "../units";
import { WCS_LIST, type Wcs } from "../wcs";
import { selectWcs, wcsAvailable, wcsLocked } from "../wcsSync";
import { streamState } from "../machineStream";
import { loadedJobSide } from "../jobFlow";
import {
  CORNERS, JAW_DEFAULTS, MAX_PLACE_NAME,
  type Corner, type Place, type XY,
} from "../places";
import { activePlace, dropPlace, machineKey, places, PLACES_CHANGED, putPlace, setActivePlace } from "../placesStore";
import { fromZeroNow, placesNow, zeroBlockedNow } from "../placesRust";
import { askChoice } from "./unsavedDialog";
import { panelHtml } from "./panelTpl";
import { loadRustUi } from "../rustUi";

let log: (s: string) => void = () => {};
let redraw = () => {};
let busy = false;

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function placesSectionHtml(): string {
  return panelHtml("placesSection", t);
}

const num = (k: string) => parseFloat(machine.settings.get(k) ?? "");
/** wie in limitGuard.ts: Referenzfahrt eingeschaltet und seither kein Alarm */
const homed = () => ((num("$22") | 0) & 1) === 1 && machine.homeState !== "lost" && machine.homeState !== "pending";
const currentZero = (): XY => ({ x: machine.status.mpos[0] - machine.status.wpos[0], y: machine.status.mpos[1] - machine.status.wpos[1] });

function blockInput() {
  const back = !!activeSetup() && (streamState.loadedLines.length ? loadedJobSide() : viewSide()) === "back";
  return {
    connected: machine.connected, grbl: wcsAvailable(), rotary: rotary.on && !isPlasma(), back,
    locked: busy || wcsLocked(), homed: homed(), inches: reportsInches(machine.settings.get("$13"))
  };
}
const blocked = () => zeroBlockedNow(blockInput());
const mposXY = () => ({ x: machine.status.mpos[0], y: machine.status.mpos[1] });
/** Rechnung für einen Platz: nur Rust (placesRust.ts) */
const calc = (p: Place, s = getStock()) => placesNow(p, s, currentZero(), mposXY(), blockInput());
/** $$ holen, falls noch unbekannt – ohne $22 wüssten wir nicht, ob die Maschine referenziert */
async function needSettings() {
  if (machine.settings.has("$22") || wcsLocked()) return;
  try { await sendAndWait("$$", 5000, true); } catch { /* dann gilt „nicht referenziert“ */ }
}

export function initPlacesPanel(redrawFn: () => void, logFn: (s: string) => void) {
  redraw = redrawFn; log = logFn;
  // Liste, Info-Zeilen und das Fenster „Platz“ verdrahtet src-ui/placesw.rs.
  // „Nullpunkt hierher“ (G10) und „Backen einfügen“ bleiben hier und werden nur gerufen
  const host = {
    t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (s: string) => log(s), places: () => places(), active: () => activePlace(),
    setActive: (id: string) => setActivePlace(id), drop: (id: string) => dropPlace(id), put: (p: Place) => putPlace(p),
    calc: (p: Place) => calc(p), blocked: () => blocked(), stock: () => getStock(), fmt: (v: number) => fmtLenU(v), machine,
    wcsAvailable: () => wcsAvailable(), homed: () => homed(), zeroHere: () => { void zeroHere(); }, insertJaws: () => insertJaws(),
    confirm: (m: string) => window.confirm(m), needSettings: () => needSettings(), mpos: () => mposXY(),
    fromZero: (c: Corner) => fromZeroNow(currentZero(), getStock(), c), newId: () => newId(), mode: () => getMachineMode(),
    machineKey: () => machineKey(), corners: CORNERS, wcsList: WCS_LIST, maxName: MAX_PLACE_NAME, jawDefaults: JAW_DEFAULTS,
    ev: { places: PLACES_CHANGED, mode: MODE_CHANGED, stock: STOCK_CHANGED, machine: MACHINE_EVENT },
  };
  void loadRustUi().then(ui => ui!.places_panel_init(host));
}

/** X/Y-Nullpunkt auf den Platz setzen. Es fährt nichts; vor dem Senden wird alles noch einmal geprüft */
async function zeroHere() {
  const p = activePlace();
  if (!p || busy || isLathe()) return;
  await needSettings();
  let why = blocked();
  if (why) { log(t("place.why." + why)); return; }
  const s = getStock(), z: XY = calc(p, s).zero, conn = machine.port;
  const go = await askChoice(t("place.zero"), t("place.ask", {
    name: p.name, corner: t("place.c." + p.corner), w: fmtLenU(s.w), h: fmtLenU(s.h), x: fmtLenU(z.x), y: fmtLenU(z.y),
    wcs: p.wcs || machine.wcs || "G54"
  }), [{ key: "yes", label: t("place.askYes"), primary: true }, { key: "no", label: t("ko.cancel"), cancel: true }]);
  if (go !== "yes") return;
  // während des Fensters kann sich alles geändert haben (andere Maschine, Job, Alarm, Rohteil)
  const q = activePlace(), z2: XY | null = q && calc(q).zero;
  if (!q || !z2 || q.id !== p.id || machine.port !== conn || z2.x !== z.x || z2.y !== z.y) { log(t("place.changed")); return; }
  why = blocked();
  if (why) { log(t("place.why." + why)); return; }
  if (p.wcs && machine.wcs !== p.wcs) {
    await selectWcs(p.wcs as Wcs);
    if (machine.wcs !== p.wcs) return; // selectWcs hat gemeldet, warum
  }
  why = blocked();
  if (why || machine.port !== conn) { log(t("place.why." + (why || "connect"))); return; }
  busy = true;
  try {
    // G10-Befehl aus der Lage von jetzt; das Rohteil ist dasselbe wie oben geprüft (z2 = z)
    const a = await sendAndWait(calc(p).command, 4000, true);
    log(a.ok ? t("place.done", { name: p.name }) : t("place.failed"));
  } catch { log(t("place.failed")); }
  finally { busy = false; }
}

/** Backen als Sperrzonen in die Zeichnung: Eilfahrten darüber werden angehoben. Früher eingefügte Backen werden ersetzt */
function insertJaws() {
  const p = activePlace();
  const j = p && calc(p).jaws;
  if (!p || !j) return;
  const made = [j.fixed, j.moving].map(r => {
    const sh: any = createPolyline(makeRectPoints(r.x * MM_TO_PIXEL, r.y * MM_TO_PIXEL, (r.x + r.w) * MM_TO_PIXEL, (r.y + r.h) * MM_TO_PIXEL), true, "outside");
    sh.keepOut = { height: p.jawZ, margin: KEEP_MARGIN };
    sh.placeJaw = true;
    return sh;
  });
  const st = app();
  st.shapes = [...st.shapes.filter((s: any) => !s.placeJaw), ...made];
  st.selectedShapeIds = [];
  checkpoint(); redraw();
  log(t("place.jawsDone", { z: fmtLenU(p.jawZ + KEEP_MARGIN) }));
}
