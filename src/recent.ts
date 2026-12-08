/**
 * ZULETZT BENUTZTE PROJEKTE (Oberfläche) – Liste und Freigabe führt der Rust-Teil (src-tauri/src/recent.rs).
 * Merken mit kleinem Bild der Zeichnung, Liste, Freigeben und Entfernen laufen in Rust (src-ui/recentw.rs).
 */
import { invoke } from "@tauri-apps/api/core";
import { allShapes } from "./editor/beds";
import { shapeToPaths, shapeBounds } from "./shapeTransform";
import { state } from "./main";
import { smallBegin, smallPaint } from "./rustSmallPaint";
import { rustUiNow } from "./rustUi";

export interface RecentItem { path: string; name: string; folder: string; used: number; thumb: string; exists: boolean }

const host = () => ({ invoke, allShapes, shapeToPaths, shapeBounds, state, smallBegin, smallPaint });

/** Kleines Bild der Zeichnung (aktuelles Bett, sonst alle); "" = nichts zu zeichnen */
export function drawThumb(shapes: any[], w = 240, h = 150): string { return rustUiNow()?.recent_thumb(host(), shapes, w, h) ?? ""; }
/** Nach Öffnen/Speichern merken (im Hintergrund; geht es nicht, fehlt nur der Eintrag) */
export function noteRecent(path: string) { rustUiNow()?.recent_note(host(), path); }
export async function recentList(): Promise<RecentItem[]> { return (await rustUiNow()?.recent_list(host())) ?? []; }
/** Datei wieder freigeben; false = nicht (mehr) möglich */
export async function recentAllow(path: string): Promise<boolean> { return !!(await rustUiNow()?.recent_allow(host(), path)); }
export async function recentRemove(path: string | null) { await rustUiNow()?.recent_remove(host(), path); }
