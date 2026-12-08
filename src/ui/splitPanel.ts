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
 * Fenster, Inhalt, Hinweistexte, Ziehen und Zeichnen macht src-ui/splitpw.rs (Inhalt: splith.rs); hier stehen nur die
 * Rechnungen, die es über den host ruft.
 * Hier wird nichts an die Maschine geschickt. Es stehen nur eigene Texte und Zahlen im HTML.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi, rustUiNow } from "../rustUi";
import { app, bedSizeMm } from "../editor/editorState";
import { activeBed, bedName, bedPiece, bedSplit, pieceBeds, setBedSplit, splitSource, switchBed, twoSidedOn } from "../editor/beds";
import { MM_TO_PIXEL, groupBounds, newId } from "../shapeTransform";
import { fmtLenShort, fmtLenU, unitName } from "../units";
import { openToolPanel } from "./toolPanel";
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
/** was src-ui/splitpw.rs für die Hinweistexte braucht */
const IH = { t, fmtLenShort, fmtLenU, unitName };

/** Hinweis als Text (rechnet src-ui/splitpw.rs) */
export function issueText(i: Issue, kind: SplitKind = splitKind()): string {
  return rustUiNow()!.split_issue_text(IH, i, kind);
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
    openToolPanel: (o: any) => openToolPanel(o),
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
