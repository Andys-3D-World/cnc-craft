/**
 * LINKED COPIES IN THE EDITOR – the logic is in ../linkedCopies.ts (pure, tested), the wiring in src-ui/linkedw.rs
 * (WebAssembly): sync after every user action (undo history), commands (duplicate linked, select original, unlink), the
 * guard for the node tool, and the marker on the canvas. This file only passes things on.
 */
import { app, toScreen } from "./editorState";
import { linkLists, otherLists, bedName } from "./beds";
import { t } from "../i18n/i18n";
import { groupBounds, newId, shapeToPaths } from "../shapeTransform";
import { isLinked, linkClones, referencedIds, unlinkShapes, stripLinks } from "../linkedCopies";
import { refreshChecked, relinkChecked, setLinkReport, syncChecked } from "./linkRust";
import { rustUiNow } from "../rustUi";

function host() {
  return {
    app, toScreen, linkLists, otherLists, bedName, t, groupBounds, newId, shapeToPaths, isLinked, referencedIds, unlinkShapes,
    refreshChecked, relinkChecked, setLinkReport, syncChecked
  };
}

export function initLinks(appendToConsole: (s: string) => void) { rustUiNow()?.lk_init(host(), appendToConsole); }

/**
 * Linked copies of a selection: loose shapes are first grouped into one part (so holes stay with their outline
 * when only one of them is changed later). Returns the selection to copy.
 */
export function prepareLinkSources(sel: any[]): any[] { return rustUiNow()?.lk_prepare(host(), sel) ?? sel; }

/** Mark freshly made clones of `sources` as linked copies */
export function markLinked(sources: any[], clones: any[]) { linkClones(sources, clones); }

/** The node tool must not take a linked copy (its shape comes from the original) */
export function guardLinked(s: any): boolean { return rustUiNow()?.lk_guard(host(), s) ?? isLinked(s); }

/** Selected linked copies become normal shapes */
export function unlinkSelection(sel: any[]) { rustUiNow()?.lk_unlink(host(), sel); }

/** Select the originals of the selected copies (if they are on this bed) */
export function selectOriginal(sel: any[]) { rustUiNow()?.lk_select_original(host(), sel); }

/** Select the original(s) and all linked copies on this bed */
export function selectFamily(sel: any[]) { rustUiNow()?.lk_select_family(host(), sel); }

/** Context menu: is anything linked in this selection? */
export function linkState(sel: any[]): { copies: number; originals: number } {
  return rustUiNow()?.lk_state(host(), sel) ?? { copies: 0, originals: 0 };
}

/** Generator made again: copies that showed the old parts now show the new ones (all beds) */
export function relinkGenerated(oldParts: any[], made: any[]) { rustUiNow()?.lk_relink(host(), oldParts, made); }

/** Shapes leave the drawing in another form (other side of a two-sided job): no link data on them */
export function dropLinks(list: any[]) { stripLinks(list); }

/** Chain badge on each linked copy (hollow) and each original with copies (filled); dashed outline of the family */
export function drawLinkMarks(ctx: CanvasRenderingContext2D, selectedIds: string[]) { rustUiNow()?.lk_draw(host(), ctx, selectedIds); }
