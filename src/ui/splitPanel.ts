/**
 * GROSSES TEIL TEILEN – Bedienung (Geometrie: seamSplit.ts, Betten und Werkzeuge: splitJob.ts)
 *
 *  - Fenster neben der Zeichenfläche: gleichmäßig/passend teilen, Fugen-Liste, Einstellungen der gewählten Fuge,
 *    Stücke mit Größe (rot = passt nicht aufs Bett), Hinweise
 *  - Zeichenfläche: Fugen mit ihrer Verbindung, Stücke eingefärbt und beschriftet; Fugen lassen sich ziehen
 *  - ohne offenes Fenster zeigt das Original-Bett seine Fugen als gestrichelte Linien mit den Stück-Namen
 *  - Laser: welche Ebenen durchschneiden (ihre geschlossenen Formen sind der Umriss), wird hier angehakt;
 *    Plasma: die Regel steht als Text da (alle geschlossenen Formen „Außen“/„Innen“)
 *
 * Fenster, Ziehen und Zeichnen macht src-ui/splitpw.rs; hier stehen nur die Rechnungen, die es über den host ruft.
 * Hier wird nichts an die Maschine geschickt. Es stehen nur eigene Texte und Zahlen im HTML.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { app, bedSizeMm } from "../editor/editorState";
import { activeBed, bedName, bedPiece, bedSplit, pieceBeds, setBedSplit, splitSource, switchBed, twoSidedOn } from "../editor/beds";
import { MM_TO_PIXEL, groupBounds, newId } from "../shapeTransform";
import { fmtLenShort, fmtLenU, unitName } from "../units";
import { openToolPanel, rowCss, checkCss } from "./toolPanel";
import {
  cloneSplit, defaultSeam, fitGrid, gridSeams, cleanSeam, MAX_SEAMS, SEAM_JOINTS,
  type Issue, type Seam, type SeamAxis, type SplitKind, type SplitResult, type SplitSetup,
} from "../seamSplit";
import { computeSplit, makePieces, splitBlocked, splitKind, splitOptions } from "../splitJob";
import { laserCutLayers } from "../splitBeamRust";
import { MODE_CHANGED } from "../machineMode";
import { LAYERS_CHANGED } from "../laserLayers";
import { PLASMA_CHANGED } from "../plasmaCuts";

let redraw = () => {};
let log: (s: string) => void = () => {};

const K = MM_TO_PIXEL;
const esc = (s: string) => s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));

/** Texte, die bei Laser/Plasma anders lauten (dort gibt es keinen Fräser, sondern einen Schnittspalt) */
const BEAM_ISSUE: Partial<Record<Issue["code"], string>> = { knobSmall: "knobSmallBeam", fingerSmall: "fingerSmallBeam" };

/** Hinweis als Text */
export function issueText(i: Issue, kind: SplitKind = splitKind()): string {
  const p: Record<string, string | number> = {
    seam: (i.seam ?? 0) + 1, piece: i.piece ?? "", n: i.n ?? 0,
    v: i.v !== undefined ? fmtLenU(i.v, 2) : "", w: i.w !== undefined ? fmtLenShort(i.w, 1) : "", h: i.h !== undefined ? fmtLenShort(i.h, 1) : "",
    x: i.x !== undefined ? fmtLenShort(i.x, 1) : "", y: i.y !== undefined ? fmtLenShort(i.y, 1) : "", u: unitName(),
  };
  return t("seam.i." + ((kind !== "mill" && BEAM_ISSUE[i.code]) || i.code), p);
}

// =====================================================================
// FENSTER
// =====================================================================

/** Inhalt des Fensters als HTML – ruft src-ui/splitpw.rs über den host (das Fenster selbst zeichnet Rust) */
function bodyHtml(kind: SplitKind, stored: boolean, hint: string): string {
  const numRow = (label: string, id: string, attrs: string) => `<label style="${rowCss}">${label}<input type="number" id="${id}" class="prop-input" style="width:84px;" ${attrs}></label>`;
  return `
      <div style="font-size:0.78rem;color:var(--text-muted);">${esc(hint)}</div>
      ${kind === "laser" ? `<div style="font-size:0.78rem;display:flex;flex-direction:column;gap:4px;border:1px solid var(--border-color);border-radius:8px;padding:6px 8px;">
        <b style="font-size:0.82rem;">${esc(t("seam.cutLayers"))}</b>
        <div id="ss-cut" style="display:flex;flex-wrap:wrap;gap:4px 12px;"></div>
        <span style="color:var(--text-muted);">${esc(t("seam.ruleLaser"))} <span id="ss-cut-auto"></span></span>
      </div>` : kind === "plasma" ? `<div style="font-size:0.78rem;color:var(--text-muted);border:1px solid var(--border-color);border-radius:8px;padding:6px 8px;">${esc(t("seam.rulePlasma"))}</div>` : ""}
      <div style="display:flex;gap:6px;align-items:center;font-size:0.85rem;flex-wrap:wrap;">
        <button type="button" class="btn-secondary btn-compact" data-act="fit" title="${esc(t(kind === "mill" ? "seam.fitTip" : "seam.fitTipBeam"))}">⤢ ${esc(t("seam.fit"))}</button>
        <input type="number" id="ss-cols" data-unit="none" class="prop-input" min="1" max="${MAX_SEAMS + 1}" step="1" style="width:46px;" title="${esc(t("seam.cols"))}">
        ×
        <input type="number" id="ss-rows" data-unit="none" class="prop-input" min="1" max="${MAX_SEAMS + 1}" step="1" style="width:46px;" title="${esc(t("seam.rows"))}">
        <button type="button" class="btn-secondary btn-compact" data-act="even" title="${esc(t("seam.evenTip"))}">${esc(t("seam.even"))}</button>
      </div>
      <b style="font-size:0.85rem;">${esc(t("seam.list"))}</b>
      <div id="ss-list" style="display:flex;flex-direction:column;gap:3px;max-height:120px;overflow:auto;flex-shrink:0;"></div>
      <div style="display:flex;gap:6px;">
        <button type="button" class="btn-secondary btn-compact" data-act="addx" style="flex:1;">＋ ${esc(t("seam.addX"))}</button>
        <button type="button" class="btn-secondary btn-compact" data-act="addy" style="flex:1;">＋ ${esc(t("seam.addY"))}</button>
        <button type="button" class="btn-secondary btn-compact" data-act="del" title="${esc(t("seam.del"))}">🗑</button>
      </div>
      <div id="ss-fields" style="display:flex;flex-direction:column;gap:6px;">
        ${numRow(esc(t("seam.pos")), "ss-pos", `data-unit="mm" step="1"`)}
        <label style="${rowCss}">${esc(t("seam.joint"))}
          <select id="ss-joint" class="prop-input" style="width:170px;">${SEAM_JOINTS.map(j => `<option value="${j}">${esc(t("seam.joint." + j))}</option>`).join("")}</select></label>
        <span id="ss-size-row">${numRow(esc(t("seam.sizeKnob")), "ss-size", `data-unit="mm" min="1" step="1"`)}</span>
        <span id="ss-fsize-row">${numRow(esc(t("seam.sizeFinger")), "ss-fsize", `data-unit="mm" min="1" step="1"`)}</span>
        <span id="ss-depth-row">${numRow(esc(t("seam.depth")), "ss-depth", `data-unit="mm" min="0.5" step="1"`)}</span>
        <span id="ss-count-row">${numRow(esc(t("seam.count")), "ss-count", `data-unit="none" min="0" max="200" step="1"`)}</span>
        <span id="ss-spacing-row">${numRow(esc(t("seam.spacing")), "ss-spacing", `data-unit="mm" min="2" step="10"`)}</span>
        <span id="ss-clear-row">${numRow(esc(t("seam.clear")), "ss-clear", `data-unit="mm" min="0" max="5" step="0.05"`)}</span>
        <label style="${checkCss}" id="ss-alt-row"><input type="checkbox" id="ss-alt"> ${esc(t("seam.alt"))}</label>
        <button type="button" class="btn-secondary btn-compact" data-act="all">${esc(t("seam.toAll"))}</button>
      </div>
      <div id="ss-gap" style="font-size:0.78rem;color:var(--text-muted);"></div>
      <b style="font-size:0.85rem;">${esc(t(kind === "mill" ? "seam.pieces" : "seam.piecesBeam"))}</b>
      <div id="ss-pieces" style="display:flex;flex-wrap:wrap;gap:4px;font-size:0.8rem;"></div>
      <div id="ss-issues" style="font-size:0.78rem;display:flex;flex-direction:column;gap:3px;"></div>
      <div style="font-size:0.75rem;color:var(--text-muted);">${esc(t(kind === "laser" ? "seam.testNoteLaser" : kind === "plasma" ? "seam.testNotePlasma" : "seam.testNote"))}</div>
      ${stored ? `<button type="button" class="btn-secondary btn-compact" data-act="remove">${esc(t("seam.remove"))}</button>` : ""}`;
}

export function openSplitPanel() {
  rustSplit?.open();
}

/** Wird nach dem normalen Zeichnen aufgerufen (main.ts) – ohne Fugen passiert nichts */
export function drawSplit(ctx: CanvasRenderingContext2D) {
  rustSplit?.draw(ctx);
}

/** Fenster, Ziehen und Zeichnen macht src-ui/splitpw.rs */
let rustSplit: { open: () => void; draw: (ctx: CanvasRenderingContext2D) => void } | null = null;

export function initSplitPanel(onRedraw: () => void, onLog: (s: string) => void) {
  redraw = onRedraw;
  log = onLog;
  const host = {
    t, log: (s: string) => log(s), redraw: () => redraw(), K, app: () => app(), bedSizeMm: () => bedSizeMm(),
    activeBed: () => activeBed(), bedName: (i: number) => bedName(i), bedPiece: () => bedPiece(), bedSplit: () => bedSplit(),
    pieceBeds: (id: string) => pieceBeds(id), setBedSplit: (s: SplitSetup | null) => setBedSplit(s), splitSource: (of: string) => splitSource(of),
    switchBed: (i: number) => switchBed(i), twoSidedOn: () => twoSidedOn(), groupBounds: (l: any[]) => groupBounds(l), newId: () => newId(),
    fmtLenShort: (v: number, d: number) => fmtLenShort(v, d), fmtLenU: (v: number, d: number) => fmtLenU(v, d), unitName: () => unitName(),
    openToolPanel: (o: any) => openToolPanel(o), bodyHtml: (kind: SplitKind, stored: boolean, hint: string) => bodyHtml(kind, stored, hint),
    tx: () => Object.fromEntries(keysWithPrefix("seam.").map(k => [k, t(k)])), joints: () => SEAM_JOINTS.map(j => [j, t("seam.joint." + j)]), maxSeams: MAX_SEAMS,
    cloneSplit: (s: SplitSetup) => cloneSplit(s), defaultSeam: (a: SeamAxis, p: number, k: SplitKind) => defaultSeam(a, p, k), cleanSeam: (r: any) => cleanSeam(r),
    fitGrid: (l: any[], like: Seam, o: any) => fitGrid(l, like, o), gridSeams: (b: any, c: number, r: number, like: Seam) => gridSeams(b, c, r, like),
    computeSplit: (l: any[], s: SplitSetup) => computeSplit(l, s), makePieces: (s: SplitSetup, l: any[], r: SplitResult) => makePieces(s, l, r),
    splitBlocked: () => splitBlocked(), splitKind: () => splitKind(), splitOptions: (l: any[], s: SplitSetup) => splitOptions(l, s),
    laserCutLayers: (l: any[], s: SplitSetup) => laserCutLayers(l, s), confirm: (s: string) => window.confirm(s),
    ev: { mode: MODE_CHANGED, layers: LAYERS_CHANGED, plasma: PLASMA_CHANGED },
  };
  void loadRustUi().then(ui => { rustSplit = ui!.split_panel_init(host); });
}
