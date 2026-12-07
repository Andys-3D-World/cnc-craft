/**
 * RÜCKGÄNGIG / WIEDERHOLEN – die Arbeit macht src-ui/histst.rs (WebAssembly).
 *
 * Nach jeder Benutzer-Aktion (Maus loslassen, Taste loslassen, Feld geändert)
 * wird geprüft, ob sich die Formen geändert haben. Wenn ja, wird der vorherige
 * Stand gespeichert. So funktioniert Rückgängig automatisch für ALLE Funktionen.
 * Diese Datei reicht nur noch weiter.
 */
import { app } from "./editorState";
import { markDirty } from "./projectDirty";
import { rustUiNow } from "../rustUi";

/** A step: the drawing before it (undo) or after it (redo). `tag`: the same action also changed other beds/sides */
export interface Step { s: string; tag?: string }

/** Verlauf eines Bettes (beim Wechseln mitnehmen, damit Rückgängig nur im eigenen Bett wirkt) */
export interface HistoryState { committed: string | null; undo: Step[]; redo: Step[] }

function host() {
  return { app, markDirty };
}

/** Beds (beds.ts): take the other beds' part of a tagged step back / do it again */
export function setTagHook(f: (tag: string, dir: "undo" | "redo") => void) { rustUiNow()?.hist_set_tag_hook(f); }

/** Linked copies (editor/linked.ts): sync after a user action (true = shapes changed), refresh after undo/redo */
export function setLinkHooks(sync: (before: string) => boolean, refresh: () => boolean) {
  rustUiNow()?.hist_set_link_hooks(sync, refresh);
}

export function initHistory() { rustUiNow()?.hist_init(host()); }

/** Aktuellen Stand übernehmen (wird auch automatisch aufgerufen) */
export function checkpoint() { rustUiNow()?.hist_checkpoint(host()); }

/** An action that changed several beds at once: one undo step, without the link sync (the action did that itself) */
export function checkpointTagged(tag: string) { rustUiNow()?.hist_checkpoint_tagged(host(), tag); }

export function undo(): boolean { return rustUiNow()?.hist_undo(host()) ?? false; }
export function redo(): boolean { return rustUiNow()?.hist_redo(host()) ?? false; }
export function canUndo(): boolean { return rustUiNow()?.hist_can_undo() ?? false; }
export function canRedo(): boolean { return rustUiNow()?.hist_can_redo() ?? false; }

export function takeHistory(): HistoryState {
  return rustUiNow()?.hist_take(host()) ?? { committed: null, undo: [], redo: [] };
}

/** Verlauf übernehmen – ohne (oder wenn er nicht mehr zum Stand passt) neu beginnen */
export function putHistory(h?: HistoryState | null) { rustUiNow()?.hist_put(host(), h ?? null); }
