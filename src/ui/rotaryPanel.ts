/**
 * DREHACHSE – Bedienung (Reiter „Fräsen“/„Lasern“, nicht Plasma) und 3D-Vorschau auf dem Zylinder
 *
 * Abschnitt „Drehachse (Rotary)“: an/aus, Lage (entlang X oder Y), Drehrichtung, Anschluss (Y/X oder A), Art (Rollen/Futter), Durchmesser,
 * Rollen-Durchmesser, Y-Weg pro Umdrehung und „3D-Vorschau“. Rollen gibt es nur beim Laser (Fräse: Futter).
 * Die 3D-Vorschau (ui/view3dDialog.ts) wickelt die Zeichnung im Aussehen der Materialansicht um einen
 * Zylinder mit dem eingestellten Durchmesser – frei drehbar mit der Maus.
 */
import { t } from "../i18n/i18n";
import { rotary, setRotary, circumference, rotaryCheck, ROTARY_CHANGED } from "../rotary";
import { isPrism, type StockShape } from "../rotaryStock";
import { MACHINE_EVENT } from "../machine";
import { openView3D } from "./view3dDialog";
import { panelHtml } from "./panelTpl";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function rotarySectionHtml(): string {
  return panelHtml("rotarySection", t);
}

export function initRotaryPanel(redraw: () => void) {
  if (options.rust2d) {
    const host = { rotary, set: setRotary, t: (k: string, v?: Record<string, string | number>) => t(k, v), circumference: () => circumference(),
      check: () => rotaryCheck(), isPrism, preview: openRotaryPreview, redraw };
    void loadRustUi().then(ui => ui?.rotary_panel_init ? ui.rotary_panel_init(host) : initRotaryPanelTs(redraw));
    return;
  }
  initRotaryPanelTs(redraw);
}

function initRotaryPanelTs(redraw: () => void) {
  const $ = <E extends HTMLElement>(id: string) => document.getElementById(id) as E | null;
  const num = (id: string) => parseFloat($<HTMLInputElement>(id)?.value || "");
  const sync = () => {
    const on = $<HTMLInputElement>("rot-on"), body = $("rot-body");
    if (on) on.checked = rotary.on;
    if (body) body.style.display = rotary.on ? "" : "none";
    const set = (id: string, v: string) => { const e = $<HTMLInputElement>(id); if (e && document.activeElement !== e) e.value = v; };
    set("rot-axis", rotary.axis); set("rot-kind", rotary.kind); set("rot-along", rotary.along);
    const rev = $<HTMLInputElement>("rot-reverse");
    if (rev) rev.checked = rotary.reverse;
    // Achse entlang Y: die Drehachse steckt am X-Anschluss (statt Y)
    const port = rotary.along === "y" ? "x" : "y";
    const po = $("rot-axis-port"), ml = $("rot-mpr-label");
    if (po) po.textContent = t("rot.axis." + port);
    if (ml) ml.textContent = t(port === "x" ? "rot.mprX" : "rot.mpr");
    const h1 = $("rot-hint"), h2 = $("rot-millhint");
    if (h1) h1.textContent = t(rotary.along === "y" ? "rot.hint.y" : "rot.hint");
    if (h2) h2.textContent = t(rotary.along === "y" ? "rot.millHint.y" : "rot.millHint");
    set("rot-shape", rotary.shape); set("rot-w", String(rotary.width)); set("rot-h", String(rotary.height));
    set("rot-sides", String(rotary.sides)); set("rot-flats", String(rotary.flats));
    set("rot-d0", String(rotary.d0)); set("rot-d1", String(rotary.d1)); set("rot-len", String(rotary.coneLen));
    for (const v of ["round", "rect", "poly", "cone"]) document.querySelectorAll<HTMLElement>(".rot-only-" + v).forEach(e => { e.style.display = rotary.shape === v ? "" : "none"; });
    const sh = $("rot-shapehint");
    if (sh) {
      const b = rotary.along === "y" ? "X" : "Y";
      sh.style.display = rotary.shape === "round" ? "none" : "";
      sh.textContent = rotary.shape === "round" ? "" : t(isPrism(rotary) ? "rot.hint.prism" : "rot.hint.cone", { b, a: rotary.along === "y" ? "Y" : "X" });
    }
    set("rot-dia", String(rotary.diameter)); set("rot-roller", String(rotary.rollerDia)); set("rot-mpr", String(rotary.mmPerRot));
    const rr = $("rot-roller-row"), mr = $("rot-mpr-row");
    if (rr) rr.style.display = rotary.kind === "roller" && rotary.shape === "round" ? "" : "none";
    if (mr) mr.style.display = rotary.axis === "y" ? "" : "none";
    const info = $("rot-info");
    if (info) info.textContent = rotary.shape === "round" ? t("rot.info", { c: circumference().toFixed(1), d: rotary.diameter })
      : t("rot.info2", { name: t("rot.shape." + rotary.shape), c: circumference().toFixed(1) });
    // passt das zur verbundenen Steuerung? (ohne Verbindung: Hinweis, wofür die A-Achse geht)
    const ck = $("rot-check");
    if (ck) {
      const c = rotaryCheck();
      const text = c.block || c.warn || (rotary.axis === "a" ? t("rot.aNote") : "");
      ck.textContent = text ? (c.block ? "⛔ " : "⚠ ") + text : "";
      ck.className = "rot-check" + (c.block ? " block" : c.warn ? " warn" : "");
      ck.style.display = text ? "" : "none";
    }
  };
  $("rot-on")?.addEventListener("change", e => setRotary({ on: (e.target as HTMLInputElement).checked }));
  $("rot-axis")?.addEventListener("change", e => setRotary({ axis: (e.target as HTMLSelectElement).value === "a" ? "a" : "y" }));
  $("rot-along")?.addEventListener("change", e => setRotary({ along: (e.target as HTMLSelectElement).value === "y" ? "y" : "x" }));
  $("rot-reverse")?.addEventListener("change", e => setRotary({ reverse: (e.target as HTMLInputElement).checked }));
  $("rot-kind")?.addEventListener("change", e => setRotary({ kind: (e.target as HTMLSelectElement).value === "chuck" ? "chuck" : "roller" }));
  $("rot-shape")?.addEventListener("change", e => setRotary({ shape: (e.target as HTMLSelectElement).value as StockShape }));
  for (const [id, key] of [["rot-dia", "diameter"], ["rot-roller", "rollerDia"], ["rot-mpr", "mmPerRot"], ["rot-w", "width"], ["rot-h", "height"],
    ["rot-sides", "sides"], ["rot-flats", "flats"], ["rot-d0", "d0"], ["rot-d1", "d1"], ["rot-len", "coneLen"]] as const) {
    $(id)?.addEventListener("change", () => { const v = num(id); if (v > 0) setRotary({ [key]: v }); else sync(); });
  }
  $("rot-preview")?.addEventListener("click", () => openRotaryPreview());
  window.addEventListener(ROTARY_CHANGED, () => { sync(); redraw(); });
  window.addEventListener("cnc-language-changed", sync);
  // Verbinden / Trennen / Einstellungen gelesen: Hinweis neu prüfen
  window.addEventListener(MACHINE_EVENT, e => { if (["connected", "disconnected", "welcome", "setting", "switched"].includes((e as CustomEvent).detail?.type)) sync(); });
  sync();
}

/** 3D-Vorschau: die Zeichnung auf dem runden Teil, frei drehbar */
export function openRotaryPreview() { openView3D("cylinder"); }
