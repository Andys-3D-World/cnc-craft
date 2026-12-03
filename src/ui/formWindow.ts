/**
 * FENSTER MIT FELDERN LINKS UND BILD RECHTS (Zier-Fräsen, Foto mit dem V-Stichel): Rahmen, Felder und Knöpfe.
 * Mit dem Schalter „Rust“ zeichnet Rust das Fenster (src-ui/formwin.rs), sonst entsteht es hier als HTML – beide gleich
 * (Kennungen, Klassen). Rechnen, Bild, Einfügen, Laden und Speichern machen die Fenster selbst.
 */
import { t } from "../i18n/i18n";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

const esc = (s: string) => s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));

/** Felder des Formulars (Texte schon übersetzt); row = Kennung der Zeile (leer: keine) */
export type Field =
  | { k: "num"; id: string; label: string; unit: string; step: string; tip: string; row: string }
  | { k: "sel"; id: string; label: string; opts: [string, string][]; row: string; style: string }
  | { k: "check"; id: string; label: string; row: string; tip: string }
  | { k: "hint"; text: string }
  | { k: "btn"; id: string; cls: string; text: string };

/** Rahmen: Kennung, Breite, Überschrift (sub: Zusatz in grau, z. B. der Dateiname), Einleitung, Hinweis- und Warnzeile, Bild, Knöpfe */
export interface FrameSpec {
  ov: string;
  width: string;
  head: string;
  sub?: string;
  intro?: string;
  form: Field[];
  info: { id: string; style: string };
  warn: { id: string; style: string };
  canvas: { id: string; w?: number; h?: number; style: string };
  buttons: Field[];
  close: { id: string; text: string };
}

/** Was das Fenster anzeigt – im bisherigen Fenster das DOM, im Rust-Fenster Meldungen an Rust */
export interface Frame {
  alive(): boolean;
  canvas(): HTMLCanvasElement;
  text(id: string, s: string): void;
  off(id: string, b: boolean): void;
  show(id: string, b: boolean): void;
  /** Felder (ein Feld mit dem Cursor bleibt, wie es ist), Auswahlen, Haken */
  fill(vals: Record<string, string>, sels: Record<string, string>, checks: Record<string, boolean>): void;
  remove(): void;
}
/** Eingaben aus dem Fenster */
export type Ev = { input(id: string, v: string): void; change(id: string): void; select(id: string, v: string): void; check(id: string, on: boolean): void; click(id: string): void; close(): void };

/** HTML eines Felds im bisherigen Fenster */
function fieldHtml(f: Field): string {
  switch (f.k) {
    case "num": return `<div class="dlg-row"${f.row ? ` id="${f.row}"` : ""}${f.tip ? ` data-tip="${esc(f.tip)}"` : ""}><span>${esc(f.label)}</span><span class="dlg-num"><input id="${f.id}" type="number" step="${f.step}" class="prop-input"><em>${f.unit}</em></span></div>`;
    case "sel": return `<div class="dlg-row"${f.row ? ` id="${f.row}"` : ""}><span>${esc(f.label)}</span><select id="${f.id}" class="prop-input" style="${f.style}">${f.opts.map(([v, l]) => `<option value="${esc(v)}">${esc(l)}</option>`).join("")}</select></div>`;
    case "check": return `<label class="eng-ck"${f.row ? ` id="${f.row}"` : ""}${f.tip ? ` data-tip="${esc(f.tip)}"` : ""}><input type="checkbox" id="${f.id}"> ${esc(f.label)}</label>`;
    case "hint": return `<div class="dlg-hint">${esc(f.text)}</div>`;
    case "btn": return `<button id="${f.id}" class="${f.cls}">${esc(f.text)}</button>`;
  }
}

/** Fenster öffnen – mit dem Schalter „Rust“ von Rust gezeichnet */
export async function openFrame(spec: FrameSpec, ev: Ev): Promise<Frame> {
  document.getElementById(spec.ov)?.remove();
  const ui = options.rust2d ? await loadRustUi() : null;
  return ui?.open_form_win && options.rust2d ? frameRust(ui, spec, ev) : frameTs(spec, ev);
}

const ids = (fs: Field[], k: Field["k"]) => fs.filter(f => f.k === k).map(f => (f as { id: string }).id);

function frameTs(spec: FrameSpec, ev: Ev): Frame {
  const ov = document.createElement("div");
  ov.id = spec.ov;
  ov.className = "dlg-overlay";
  const cv = spec.canvas;
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:${spec.width};">
      <h3>${esc(spec.head)}${spec.sub !== undefined ? `<span class="dlg-hint" style="font-weight:400;">${esc(spec.sub)}</span>` : ""}</h3>
      ${spec.intro !== undefined ? `<div class="dlg-hint">${esc(spec.intro)}</div>` : ""}
      <div class="c3d-grid"><div class="c3d-form">${spec.form.map(fieldHtml).join("")}<div class="dlg-hint" id="${spec.info.id}"${spec.info.style ? ` style="${spec.info.style}"` : ""}></div><div class="dlg-hint" id="${spec.warn.id}" style="${spec.warn.style}"></div></div>
        <canvas id="${cv.id}"${cv.w ? ` width="${cv.w}"` : ""}${cv.h ? ` height="${cv.h}"` : ""} style="${cv.style}"></canvas></div>
      <div class="dlg-buttons">${spec.buttons.map(fieldHtml).join("")}<button id="${spec.close.id}" class="btn-secondary" style="margin-left:auto;">${esc(spec.close.text)}</button></div>
    </div>`;
  document.body.appendChild(ov);
  const $ = <E extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector("#" + id) as E;
  const nums = ids(spec.form, "num"), sels = ids(spec.form, "sel"), checks = ids(spec.form, "check");
  for (const id of nums) {
    $(id).addEventListener("input", () => ev.input(id, $(id).value));
    $(id).addEventListener("change", () => { $(id).blur(); ev.change(id); });
  }
  for (const id of sels) $<HTMLSelectElement>(id).addEventListener("change", () => ev.select(id, $<HTMLSelectElement>(id).value));
  for (const id of checks) $(id).addEventListener("change", () => ev.check(id, $(id).checked));
  for (const id of [...ids(spec.form, "btn"), ...ids(spec.buttons, "btn")]) $<HTMLButtonElement>(id).onclick = () => ev.click(id);
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") ev.close(); });
  $<HTMLButtonElement>(spec.close.id).onclick = ev.close;
  return {
    alive: () => ov.isConnected,
    canvas: () => $<HTMLCanvasElement>(cv.id),
    text: (id, s) => { $<HTMLElement>(id).textContent = s; },
    off: (id, b) => { $<HTMLButtonElement>(id).disabled = b; },
    show: (id, b) => { $<HTMLElement>(id).style.display = b ? "" : "none"; },
    fill: (vals, sv, cvs) => {
      for (const id of Object.keys(vals)) if (document.activeElement !== $(id)) $(id).value = vals[id];
      for (const id of Object.keys(sv)) $<HTMLSelectElement>(id).value = sv[id];
      for (const id of Object.keys(cvs)) $(id).checked = cvs[id];
    },
    remove: () => ov.remove(),
  };
}

/** Rust-Fenster (Schalter „Rust“): Rust zeichnet Rahmen und Felder, meldet Eingaben und zeigt, was zurückkommt */
function frameRust(ui: any, spec: FrameSpec, ev: Ev): Frame {
  let cb: ((json: string) => void) | null = null, open = true;
  const tell = (m: object) => cb?.(JSON.stringify(m));
  ui.open_form_win(JSON.stringify(spec), {
    bind: (f: (json: string) => void) => { cb = f; },
    input: ev.input, change: ev.change, select: ev.select, check: ev.check, click: ev.click, close: ev.close,
  });
  return {
    alive: () => open && !!document.getElementById(spec.ov),
    canvas: () => document.getElementById(spec.canvas.id) as HTMLCanvasElement,
    text: (id, s) => tell({ text: [id, s] }),
    off: (id, b) => tell({ off: [id, b] }),
    show: (id, b) => tell({ show: [id, b] }),
    fill: (vals, sels, checks) => tell({ fill: { vals, sels, checks } }),
    remove: () => { open = false; ui.close_form_win(); },
  };
}

/** Kurzformen für die Felder (Schlüssel werden hier übersetzt) */
export const fNum = (id: string, label: string, unit = "mm", step = "0.1", tipKey = "", row = ""): Field => ({ k: "num", id, label: t(label), unit, step, tip: tipKey ? t(tipKey) : "", row });
export const fSel = (id: string, label: string, opts: [string, string][], style = "width:170px;", row = ""): Field => ({ k: "sel", id, label: t(label), opts, row, style });
export const fCheck = (id: string, label: string, row = "", tipKey = ""): Field => ({ k: "check", id, label: t(label), row, tip: tipKey ? t(tipKey) : "" });
export const fHint = (key: string): Field => ({ k: "hint", text: t(key) });
export const fBtn = (id: string, cls: string, text: string): Field => ({ k: "btn", id, cls, text });
