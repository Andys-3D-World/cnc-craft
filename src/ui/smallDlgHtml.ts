/**
 * KLEINE FENSTER UND LISTEN als HTML – ohne Fenster, damit es auch in Tests läuft:
 * Formen-Bibliothek (Rahmen + Raster), Testkarte ablesen (Rahmen, Hilfe, Auswahl-Tabelle, Abschnitt), Kamera-Quellen.
 * Gebaut in Rust (src-wasm/smalldlg.rs); die *Ts-Fassungen sind die bisherigen (vorher direkt in
 * src/editor/shapeLibrary.ts, src/editor/testCardRead.ts, src/camera/camera.ts) und springen ein, wenn Rust nicht
 * antwortet oder ein Wert keine Zahl ist. NUR DAS HTML: Klicks, Speichern und Einfügen bleiben in den Modulen.
 * tests/smallDlgRust.test.ts
 */
import { rustNow } from "../wasm/rustNow.ts";

export type Tr = (key: string) => string;

/** wie esc() in testCardRead.ts */
const esc5 = (s: string) => String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
/** wie esc() in camera.ts */
const esc4 = (s: string) => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
const fin = (x: unknown) => typeof x === "number" && Number.isFinite(x);
const str = (x: unknown) => typeof x === "string";

function texts(tr: Tr, keys: string[]): Record<string, string> {
  const o: Record<string, string> = {};
  for (const k of keys) o[k] = tr(k);
  return o;
}
function ask(cmd: string, a: unknown, must?: string): string | null {
  try {
    const r = rustNow<{ html: string }>(cmd, a);
    if (r && typeof r.html === "string" && (!must || r.html.includes(must))) return r.html;
  } catch { /* bisherige Fassung */ }
  return null;
}

// ---------------------------------------------------------------- Formen-Bibliothek

export interface SlDlgIn { size: number; cats: readonly string[] }
export interface SlItem { id: string; name: string; svg: string }

export function slDlgHtml(t: Tr, d: SlDlgIn): string {
  if (fin(d.size) && d.cats.every(str)) {
    const keys = ["sl.title", ...d.cats.map(c => "sl.cat." + c), "sl.size", "sl.hint", "dlg.close"];
    const h = ask("sl_dlg", { ...d, tx: texts(t, keys) }, 'id="sl-close"');
    if (h !== null) return h;
  }
  return slDlgTs(t, d);
}
export function slDlgTs(t: Tr, d: SlDlgIn): string {
  return `
    <div class="dlg-box" role="dialog" style="width:560px;">
      <h3>🔷 ${t("sl.title")}</h3>
      <div class="sl-cats">${d.cats.map(c => `<button type="button" class="sl-cat" data-cat="${c}">${t("sl.cat." + c)}</button>`).join("")}</div>
      <div class="sl-grid" id="sl-grid"></div>
      <label class="prop-row">${t("sl.size")}<input type="number" id="sl-size" min="1" step="1" class="prop-input" value="${d.size}"></label>
      <div class="dlg-hint">${t("sl.hint")}</div>
      <div class="dlg-buttons"><button id="sl-close" class="btn-secondary" style="margin-left:auto;">${t("dlg.close")}</button></div>
    </div>`;
}

export function slGridHtml(items: SlItem[]): string {
  if (items.every(s => str(s.id) && str(s.name) && str(s.svg))) {
    const h = ask("sl_grid", { items });
    if (h !== null) return h;
  }
  return slGridTs(items);
}
export function slGridTs(items: SlItem[]): string {
  return items.map(s => `<button type="button" class="sl-item" data-id="${s.id}" title="${s.name}">${s.svg}<span>${s.name}</span></button>`).join("");
}

// ---------------------------------------------------------------- Testkarte ablesen

const HELP_KEYS = [1, 2, 3, 4, 5, 6].map(i => "tcard.help." + i);
const TC_KEYS = ["tcard.readTitle", "tcard.readDesc", "tcard.material", "tcard.thickness", "tcard.helpTitle", "tcard.close", ...HELP_KEYS];

export function tcHelpHtml(t: Tr): string {
  return ask("tc_help", { tx: texts(t, HELP_KEYS) }, '<ul class="tc-help-list">') ?? tcHelpTs(t);
}
export function tcHelpTs(t: Tr): string {
  return `<ul class="tc-help-list">${[1, 2, 3, 4, 5, 6].map(i => `<li>${esc5(t("tcard.help." + i))}</li>`).join("")}</ul>`;
}

export interface TcDlgIn { material: string; thickness: number }
export function tcDlgHtml(t: Tr, d: TcDlgIn): string {
  if (str(d.material) && fin(d.thickness)) {
    const h = ask("tc_dlg", { ...d, tx: texts(t, TC_KEYS) }, 'id="tcr-close"');
    if (h !== null) return h;
  }
  return tcDlgTs(t, d);
}
export function tcDlgTs(t: Tr, d: TcDlgIn): string {
  const esc = esc5, material = d.material, thickness = d.thickness;
  return `
    <div class="dlg-box" role="dialog" style="width:680px;">
      <h3>🔍 ${esc(t("tcard.readTitle"))}</h3>
      <div class="dlg-hint">${esc(t("tcard.readDesc"))}</div>
      <label class="dlg-row"><span>${esc(t("tcard.material"))}</span><input id="tcr-material" type="text" maxlength="60" value="${esc(material)}" style="width:200px;"></label>
      <label class="dlg-row"><span>${esc(t("tcard.thickness"))}</span><span class="dlg-num"><input id="tcr-thickness" type="number" step="0.5" min="0" value="${thickness}"><em>mm</em></span></label>
      <div id="tcr-body"></div>
      <details class="tc-help"><summary>${esc(t("tcard.helpTitle"))}</summary>${tcHelpTs(t)}</details>
      <div class="dlg-buttons"><button id="tcr-close" class="btn-primary">${esc(t("tcard.close"))}</button></div>
    </div>`;
}

/** Ein Feld der Testkarte (ReadCell aus testCard.ts): Zeile r, Spalte c und die Werte */
export interface TcCell { r: number; c: number; power: number; speed: number; interval: number; v?: number; scanMm?: number }
/** Art der Tabelle: Raster Leistung × Geschwindigkeit, Linienabstand, Schnittbreite, Versatz hin/zurück */
export type TcKind = "grid" | "interval" | "kerf" | "scan";
/** Aufschrift, Zeilenkopf (gilt vom ersten Feld der Zeile) und Tönung je Art – wie bisher in testCardRead.ts */
const TC_KIND: Record<TcKind, { text: (c: TcCell) => string; head: (c: TcCell) => string; tint: (c: TcCell) => number }> = {
  grid: { text: c => `${c.power}`, head: c => `${c.speed}`, tint: c => 0.1 + 0.8 * c.power / 100 },
  interval: { text: c => `${c.v ?? c.interval}`, head: () => "", tint: () => 0.45 },
  kerf: { text: c => `${c.v}`, head: () => "", tint: () => 0.3 },
  scan: { text: c => `${c.scanMm}`, head: c => `${c.speed}`, tint: () => 0.3 },
};
/** Zahlen, die die Art braucht (NaN/fehlend geht nicht durch JSON → dann baut das Fenster selbst) */
const tcOk = (k: TcKind, c: TcCell) => fin(c.r) && fin(c.c) && (
  k === "grid" ? fin(c.power) && fin(c.speed)
    : k === "interval" ? (c.v === undefined || c.v === null ? fin(c.interval) : fin(c.v))
      : k === "kerf" ? fin(c.v) : fin(c.scanMm) && fin(c.speed));

export function tcTableHtml(kind: TcKind, cells: TcCell[]): string {
  if (kind in TC_KIND && cells.every(c => tcOk(kind, c))) {
    const h = ask("tc_table", { kind, cells: cells.map(c => ({ r: c.r, c: c.c, power: c.power, speed: c.speed, interval: c.interval, v: c.v ?? null, scanMm: c.scanMm ?? null })) });
    if (h !== null) return h;
  }
  return tcTableTs(kind, cells);
}
export function tcTableTs(kind: TcKind, cells: TcCell[]): string {
  const esc = esc5, k = TC_KIND[kind];
  const rows = [...new Set(cells.map(c => c.r))];
  return rows.map(r => {
    const inRow = cells.filter(c => c.r === r);
    const head = k.head(inRow[0]);
    return `<div class="tc-row">${head ? `<span class="tc-head">${esc(head)}</span>` : ""}${inRow.map(c =>
      `<button type="button" class="tc-cell" data-r="${c.r}" data-c="${c.c}" style="--a:${k.tint(c).toFixed(2)}">${esc(k.text(c))}</button>`).join("")}</div>`;
  }).join("");
}

/** Abschnitts-Überschrift ("tc-sect") oder Hinweis „nichts gefunden“ ("dlg-hint") */
export type TcDivKind = "tc-sect" | "dlg-hint";
export function tcDivHtml(cls: TcDivKind, text: string): string {
  return (str(text) ? ask("tc_div", { cls, text }) : null) ?? tcDivTs(cls, text);
}
export function tcDivTs(cls: TcDivKind, text: string): string {
  return `<div class="${cls}">${esc5(text)}</div>`;
}

// ---------------------------------------------------------------- Kamera-Quellen

/** label: Name der Kamera, schon mit Ersatz „Kamera n“ */
export interface CamSrc { id: string; label: string }
export function camSrcHtml(t: Tr, cams: CamSrc[]): string {
  if (cams.every(c => str(c.id) && str(c.label))) {
    const h = ask("cam_src", { cams, tx: texts(t, ["cam.choose", "cam.ipCam"]) }, '<option value="ip">');
    if (h !== null) return h;
  }
  return camSrcTs(t, cams);
}
export function camSrcTs(t: Tr, cams: CamSrc[]): string {
  const esc = esc4;
  const opts = [`<option value="">${esc(t("cam.choose"))}</option>`];
  cams.forEach(d => opts.push(`<option value="dev:${esc(d.id)}">🎥 ${esc(d.label)}</option>`));
  opts.push(`<option value="ip">🌐 ${esc(t("cam.ipCam"))}</option>`);
  return opts.join("");
}
