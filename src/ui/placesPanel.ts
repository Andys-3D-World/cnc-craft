/**
 * FESTE SPANNPLÄTZE – Bedienung (Rechnung: places.ts, Speicher: placesStore.ts)
 *
 * Ein Platz merkt sich, wo an der Maschine das Rohteil immer anliegt. „Nullpunkt hierher“ setzt daraus X/Y, es FÄHRT NICHTS,
 * und Z bleibt immer, wie es ist. Nur GRBL-Familie und nur nach der Referenzfahrt: sonst stimmen Maschinen-Koordinaten nicht.
 * Liste, Info-Zeilen und das Fenster „Platz“ sind ein Rust-Teil (src-ui/placesw.rs); Sperrgrund, Rechnung,
 * „Nullpunkt hierher“ (G10) und „Backen einfügen“ macht src-ui/placesh.rs. Hier nur der host.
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
import { WCS_LIST } from "../wcs";
import { selectWcs, wcsAvailable, wcsLocked } from "../wcsSync";
import { streamState } from "../machineStream";
import { loadedJobSide } from "../jobFlow";
import { CORNERS, JAW_DEFAULTS, MAX_PLACE_NAME, type Corner, type Place } from "../places";
import { activePlace, dropPlace, machineKey, places, PLACES_CHANGED, putPlace, setActivePlace } from "../placesStore";
import { fromZeroNow, placesNow, zeroBlockedNow } from "../placesRust";
import { askChoice } from "./unsavedDialog";
import { panelHtml } from "./panelTpl";
import { loadRustUi } from "../rustUi";

let log: (s: string) => void = () => {};
let redraw = () => {};

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function placesSectionHtml(): string {
  return panelHtml("placesSection", t);
}

/** Was placesh.rs braucht: Maschine, Rohteil, Rechnung (places.rs), Rückfrage, Zeichnung */
const P = {
  t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (s: string) => log(s), machine, sendAndWait, activeSetup, streamState,
  loadedJobSide, viewSide, wcsAvailable, wcsLocked, rotary: () => rotary, isPlasma, isLathe, reportsInches, zeroBlockedNow, placesNow, fromZeroNow,
  getStock, activePlace, askChoice, fmtLenU, selectWcs, app, createPolyline, makeRectPoints, K: MM_TO_PIXEL, KEEP_MARGIN, checkpoint,
  redraw: () => redraw(),
};

export function initPlacesPanel(redrawFn: () => void, logFn: (s: string) => void) {
  redraw = redrawFn; log = logFn;
  void loadRustUi().then(ui => ui!.places_panel_init({
    t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (s: string) => log(s), places: () => places(), active: () => activePlace(),
    setActive: (id: string) => setActivePlace(id), drop: (id: string) => dropPlace(id), put: (p: Place) => putPlace(p),
    calc: (p: Place) => ui!.places_calc(P, p), blocked: () => ui!.places_blocked(P), stock: () => getStock(), fmt: (v: number) => fmtLenU(v), machine,
    wcsAvailable: () => wcsAvailable(), homed: () => ui!.places_homed(P), zeroHere: () => { void ui!.places_zero_here(P); },
    insertJaws: () => ui!.places_insert_jaws(P), confirm: (m: string) => window.confirm(m), needSettings: () => ui!.places_need_settings(P),
    mpos: () => ui!.places_mpos(P), fromZero: (c: Corner) => ui!.places_from_zero(P, c), newId: () => newId(), mode: () => getMachineMode(),
    machineKey: () => machineKey(), corners: CORNERS, wcsList: WCS_LIST, maxName: MAX_PLACE_NAME, jawDefaults: JAW_DEFAULTS,
    ev: { places: PLACES_CHANGED, mode: MODE_CHANGED, stock: STOCK_CHANGED, machine: MACHINE_EVENT },
  }));
}
