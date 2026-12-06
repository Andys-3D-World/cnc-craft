/**
 * FESTE SPANNPLÄTZE – Bedienung (Rechnung: places.ts, Speicher: placesStore.ts)
 *
 * Ein Platz merkt sich, wo an der Maschine das Rohteil immer anliegt. „Nullpunkt hierher“ setzt daraus X/Y, es FÄHRT NICHTS,
 * und Z bleibt immer, wie es ist. Nur GRBL-Familie und nur nach der Referenzfahrt: sonst stimmen Maschinen-Koordinaten nicht.
 * Texte (Namen) gehen durch esc().
 */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT, sendAndWait } from "../machine";
import { app, options } from "../editor/editorState";
import { checkpoint } from "../editor/history";
import { viewSide } from "../editor/beds";
import { activeSetup } from "../twoSidedJob";
import { getMachineMode, isLathe, isPlasma, MODE_CHANGED } from "../machineMode";
import { KEEP_MARGIN } from "../keepOut";
import { rotary } from "../rotary";
import { esc } from "../setupSheet";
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
import { drawOptions, rustDraw } from "./rustLists";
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
  // Schalter „Rust“: Liste, Info-Zeilen und das Fenster „Platz“ verdrahtet src-ui/placesw.rs.
  // „Nullpunkt hierher“ (G10) und „Backen einfügen“ bleiben hier und werden nur gerufen
  if (options.rust2d) {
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
    void loadRustUi().then(ui => ui?.places_panel_init ? ui.places_panel_init(host) : initPlacesPanelTs());
    return;
  }
  initPlacesPanelTs();
}

function initPlacesPanelTs() {
  const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T | null;
  const sel = $<HTMLSelectElement>("place-list");
  if (!sel) return;

  let shown = "";
  const fillList = () => {
    const a = activePlace();
    // Schalter „Rust“: Einträge und Info-Zeilen zeichnet src-ui/jobw.rs
    drawOptions(sel, [{ v: "", l: t(places().length ? "place.none" : "place.empty") }, ...places().map(p => ({ v: p.id, l: p.name }))]);
    sel.value = a?.id || "";
    shown = "\0"; // nie gleich einem echten Inhalt: auch leere Info-Zeilen neu zeichnen
    refresh();
  };
  const refresh = () => {
    const a = activePlace(), s = getStock(), c = a ? calc(a, s) : null, b: string = c ? c.blocked : blocked();
    const lines: { text: string; style?: string }[] = [];
    if (a && c) {
      lines.push({ text: t("place.info", { corner: t("place.c." + a.corner), x: fmtLenU(a.x), y: fmtLenU(a.y), w: fmtLenU(s.w), h: fmtLenU(s.h) }) });
      if (machine.connected && wcsAvailable() && homed() && (!a.wcs || a.wcs === machine.wcs)) {
        const o = c.offset;
        lines.push(o.ok ? { text: "✔ " + t("place.match"), style: "color:var(--color-success,#34d17b);" }
          : { text: "⚠ " + t("place.differs", { dx: fmtLenU(o.dx), dy: fmtLenU(o.dy) }), style: "color:var(--color-warning);" });
      }
      if (b) lines.push({ text: t("place.why." + b) });
    }
    const html = lines.map(l => l.style ? `<span style="${l.style}">${esc(l.text)}</span>` : esc(l.text)).join("<br>");
    if (html !== shown) {
      shown = html;
      const info = $("place-info")!;
      if (!rustDraw("mount_lines", info, lines)) info.innerHTML = html;
    }
    $<HTMLButtonElement>("place-zero")!.disabled = !a || (b !== "" && b !== "home"); // „home“: beim Klick erst $$ lesen, dann sagen, warum
    $<HTMLButtonElement>("place-edit")!.disabled = !a;
    $<HTMLButtonElement>("place-del")!.disabled = !a;
    $<HTMLButtonElement>("place-jaws")!.disabled = a?.kind !== "vise";
  };

  sel.addEventListener("change", () => { setActivePlace(sel.value); sel.blur(); });
  $("place-zero")!.addEventListener("click", () => { void zeroHere(); });
  $("place-new")!.addEventListener("click", () => openPlaceDialog(null));
  $("place-edit")!.addEventListener("click", () => { const a = activePlace(); if (a) openPlaceDialog(a); });
  $("place-del")!.addEventListener("click", () => {
    const a = activePlace();
    if (!a || !window.confirm(t("place.confirmDelete", { name: a.name }))) return;
    dropPlace(a.id);
    log(t("place.deleted", { name: a.name }));
  });
  $("place-jaws")!.addEventListener("click", insertJaws);

  for (const e of [PLACES_CHANGED, MODE_CHANGED, "cnc-language-changed", "cnc-machine-profile-changed"]) window.addEventListener(e, fillList);
  for (const e of [STOCK_CHANGED, MACHINE_EVENT]) window.addEventListener(e, refresh);
  fillList();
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

function openPlaceDialog(edit: Place | null) {
  document.getElementById("place-overlay")?.remove();
  const s0 = getStock();
  let corner: Corner = edit?.corner || "bl";
  const n = (id: string, label: string, v: number | string, extra = "") =>
    `<label class="dlg-row" ${extra}><span>${esc(label)}</span><span class="dlg-num"><input id="${id}" type="number" step="0.1" value="${esc(String(v))}"><em>mm</em></span></label>`;
  const e = edit || { ...JAW_DEFAULTS, name: "", x: "", y: "", wcs: "", kind: "stop" };
  const ov = document.createElement("div");
  ov.id = "place-overlay";
  ov.className = "dlg-overlay";
  // Schalter „Rust“: das Gerüst zeichnet src-ui/jobdlg.rs; Werte, Ecke, Übernehmen und Speichern bleiben hier
  const N = (id: string, label: string, v: number | string) => ({ id, label, value: String(v) });
  if (!rustDraw("mount_place", ov, {
    title: t(edit ? "place.editTitle" : "place.newTitle"), hint: t("place.dlgHint"), nameL: t("place.name"), name: e.name, maxLen: MAX_PLACE_NAME,
    kindL: t("place.kind"), kindStop: t("place.kind.stop"), kindVise: t("place.kind.vise"),
    cornerL: t("place.corner"), corners: CORNERS.map(c => [c, t("place.c." + c)]),
    whereText: t("place.where", { w: fmtLenU(s0.w), h: fmtLenU(s0.h) }), fromZero: t("place.fromZero"), fromPos: t("place.fromPos"),
    xy: [N("pl-x", t("place.x"), e.x), N("pl-y", t("place.y"), e.y)],
    wcsL: t("place.wcs"), wcsActive: t("place.wcsActive"), wcs: WCS_LIST,
    clampL: t("place.clamp"), clampY: t("place.clamp.y"), clampX: t("place.clamp.x"),
    jaws: [N("pl-jawW", t("place.jawW"), e.jawW), N("pl-jawD", t("place.jawD"), e.jawD), N("pl-jawOff", t("place.jawOff"), e.jawOff), N("pl-jawZ", t("place.jawZ"), e.jawZ)],
    cancel: t("ko.cancel"), save: t("tool.save"),
  })) ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:470px;max-height:92vh;overflow:auto;">
      <h3>${esc(t(edit ? "place.editTitle" : "place.newTitle"))}</h3>
      <div class="dlg-hint">${esc(t("place.dlgHint"))}</div>
      <label class="dlg-row"><span>${esc(t("place.name"))}</span><input id="pl-name" type="text" maxlength="${MAX_PLACE_NAME}" value="${esc(e.name)}" style="width:220px;"></label>
      <label class="dlg-row"><span>${esc(t("place.kind"))}</span><select id="pl-kind">
        <option value="stop">${esc(t("place.kind.stop"))}</option><option value="vise">${esc(t("place.kind.vise"))}</option></select></label>
      <div class="dlg-row"><span>${esc(t("place.corner"))}</span>
        <span style="display:grid;grid-template-columns:repeat(2,34px);gap:14px 30px;padding:6px;border:1px dashed var(--border-color);border-radius:6px;">
          ${CORNERS.map(c => `<button type="button" class="pl-corner" data-c="${c}" aria-label="${esc(t("place.c." + c))}" title="${esc(t("place.c." + c))}" style="width:34px;height:26px;padding:0;border-radius:5px;cursor:pointer;">●</button>`).join("")}
        </span></div>
      <div class="dlg-hint">${esc(t("place.where", { w: fmtLenU(s0.w), h: fmtLenU(s0.h) }))}</div>
      <div class="dlg-buttons" style="justify-content:flex-start;flex-wrap:wrap;">
        <button type="button" class="btn-secondary" id="pl-from-zero">${esc(t("place.fromZero"))}</button>
        <button type="button" class="btn-secondary" id="pl-from-pos">${esc(t("place.fromPos"))}</button>
      </div>
      ${n("pl-x", t("place.x"), e.x)}
      ${n("pl-y", t("place.y"), e.y)}
      <label class="dlg-row"><span>${esc(t("place.wcs"))}</span><select id="pl-wcs"><option value="">${esc(t("place.wcsActive"))}</option>${WCS_LIST.map(w => `<option value="${w}">${w}</option>`).join("")}</select></label>
      <div id="pl-vise" style="display:flex;flex-direction:column;gap:8px;">
        <label class="dlg-row"><span>${esc(t("place.clamp"))}</span><select id="pl-clamp"><option value="y">${esc(t("place.clamp.y"))}</option><option value="x">${esc(t("place.clamp.x"))}</option></select></label>
        ${n("pl-jawW", t("place.jawW"), e.jawW)}
        ${n("pl-jawD", t("place.jawD"), e.jawD)}
        ${n("pl-jawOff", t("place.jawOff"), e.jawOff)}
        ${n("pl-jawZ", t("place.jawZ"), e.jawZ)}
      </div>
      <div class="dlg-hint" id="pl-msg" style="color:var(--color-warning);min-height:1.2em;"></div>
      <div class="dlg-buttons">
        <button type="button" class="btn-secondary" id="pl-cancel">${esc(t("ko.cancel"))}</button>
        <button type="button" class="btn-primary" id="pl-ok">${esc(t("tool.save"))}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const q = <E extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector<E>("#" + id)!;
  const val = (id: string) => parseFloat(q(id).value);
  const msg = (m: string) => { q("pl-msg").textContent = m; };
  const kind = q<HTMLSelectElement>("pl-kind"), wcs = q<HTMLSelectElement>("pl-wcs"), clamp = q<HTMLSelectElement>("pl-clamp");
  kind.value = e.kind; wcs.value = e.wcs; clamp.value = e.clamp;
  const paint = () => {
    q("pl-vise").style.display = kind.value === "vise" ? "flex" : "none";
    ov.querySelectorAll<HTMLButtonElement>(".pl-corner").forEach(b => {
      const on = b.dataset.c === corner;
      b.setAttribute("aria-pressed", String(on));
      b.style.border = `1px solid ${on ? "var(--accent-color)" : "var(--border-color)"}`;
      b.style.background = on ? "var(--accent-color)" : "transparent";
      b.style.color = on ? "#fff" : "var(--text-muted)";
    });
  };
  kind.onchange = paint;
  ov.querySelectorAll<HTMLButtonElement>(".pl-corner").forEach(b => { b.onclick = () => { corner = b.dataset.c as Corner; paint(); }; });
  paint();

  // Stelle von der Maschine übernehmen: nur lesen, nichts senden (außer $$ für „referenziert?“)
  const take = async (from: "zero" | "pos") => {
    await needSettings();
    const why = blocked();
    if (why && why !== "back") { msg(t("place.why." + why)); return; }
    const pos = from === "pos" ? { x: machine.status.mpos[0], y: machine.status.mpos[1] } : fromZeroNow(currentZero(), getStock(), corner);
    if (!pos) { msg(t("place.why.noRust")); return; }
    q("pl-x").value = pos.x.toFixed(3); q("pl-y").value = pos.y.toFixed(3);
    msg(t(from === "pos" ? "place.tookPos" : "place.tookZero", { corner: t("place.c." + corner) }));
  };
  q("pl-from-zero").onclick = () => { void take("zero"); };
  q("pl-from-pos").onclick = () => { void take("pos"); };

  const close = () => ov.remove();
  ov.addEventListener("keydown", ev => { ev.stopPropagation(); if (ev.key === "Escape") close(); });
  ov.addEventListener("mousedown", ev => { if (ev.target === ov) close(); });
  q("pl-cancel").onclick = close;
  q("pl-ok").onclick = () => {
    const name = q("pl-name").value.trim();
    if (!name) { msg(t("rem.needName")); q("pl-name").focus(); return; }
    if (!Number.isFinite(val("pl-x")) || !Number.isFinite(val("pl-y"))) { msg(t("place.needPos")); return; }
    const p: Place = {
      id: edit?.id || newId(), name, mode: edit?.mode || getMachineMode(), machine: edit ? edit.machine : machineKey(),
      x: val("pl-x"), y: val("pl-y"), corner, wcs: wcs.value, kind: kind.value === "vise" ? "vise" : "stop",
      clamp: clamp.value === "x" ? "x" : "y", jawW: val("pl-jawW"), jawD: val("pl-jawD"), jawOff: val("pl-jawOff"), jawZ: val("pl-jawZ")
    };
    if (!putPlace(p)) { msg(t("place.full")); return; }
    setActivePlace(p.id);
    log(t("place.saved", { name }));
    close();
  };
  setTimeout(() => q("pl-name").focus(), 0);
}
