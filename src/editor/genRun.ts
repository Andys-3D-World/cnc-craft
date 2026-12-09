/**
 * NOCHMAL MIT DEM GENERATOR BEARBEITEN – Angaben und Brücke (ohne Fenster, damit sie getestet werden kann)
 *
 * Jede Form aus einem Generator trägt `gen`: Kennung des Laufs, Art des Generators, Einstellungen und ein paar Merkmale.
 * Das liegt direkt an der Form und ist damit automatisch im Projekt, im Rückgängig-Verlauf und in der Zwischenablage.
 * Alte Projekte ohne `gen` funktionieren wie immer: Es gibt dann nur keinen Menü-Eintrag.
 *
 * Merkmale je Form: r = Rolle (Art, Bearbeitung, Anritzen, geschlossen – so wie der Generator sie gemacht hat),
 * f = Punktzahl + Länge (zeigt von Hand geänderte Punkte, ändert sich beim Drehen und Verschieben nicht),
 * p = ein bis zwei Bezugspunkte (zeigen, ob der ganze Lauf nur verschoben/gedreht oder Teile einzeln bewegt wurden).
 *
 * Alles aus `gen` kann aus einer fremden Projektdatei stammen: readGen prüft den Aufbau und die Einstellungen (Rust),
 * die Fenster prüfen die einzelnen Werte danach noch einmal in ihrem load().
 */

import { rustNow } from "../wasm/rustNow.ts";

export interface GenInfo {
  id: string; type: string;
  i: number; n: number;      // Nummer der Form im Lauf, Anzahl aller Formen
  s: Record<string, any>;    // Einstellungen des Fensters
  g?: string;                // ursprüngliche Gruppe
  r: string; f: number[]; p: number[];
}

export interface RunCheck {
  missing: number;    // fehlende Teile (gelöscht, kaputt kopiert oder auf einem anderen Bett)
  extra: number;      // doppelte Teile
  edited: number;     // Punkte geändert, skaliert, umgewandelt
  moved: boolean;     // Teile einzeln bewegt oder gespiegelt
  ungrouped: number;  // Gruppe aufgelöst oder geändert
  angle: number;      // der ganze Lauf wurde um diesen Winkel gedreht (Bogenmaß)
  clean: boolean;     // nichts von Hand geändert
}

/** Nur Felder, die es in den Standardwerten gibt, und nur mit deren Datentyp – nur Rust (genrun.rs); ohne Antwort keine */
export function matchDefaults<T extends Record<string, any>>(def: T, raw: any): Partial<T> {
  if (!raw || typeof raw !== "object") return {};
  return rustNow<Partial<T>>("gen_run_check", { job: { op: "match", def, raw } }) ?? {};
}

/** `gen` einer Form prüfen – nur Rust (genrun.rs); null = keine oder kaputte Daten (oder keine Antwort: dann nicht bearbeitbar) */
export function readGen(shape: any): GenInfo | null {
  const gen = shape?.gen;
  return gen && typeof gen === "object" ? rustNow<GenInfo>("gen_run_check", { job: { op: "read", gen } }) : null;
}

// Rollen (roleOf), Kennzeichnen (tagRun), Prüfen (checkRun), Einstellungen übertragen (carrySettings) und Ersetzen (replaceRun) rechnet nur
// Rust (src-tauri/src/genrun.rs; genRunRust.ts ruft es).

// =====================================================================
// EINSTELLUNGEN ZWISCHEN FENSTER UND MECHANISMUS
// =====================================================================

export interface EditImage { name: string; bytes: Uint8Array; ratio: number; src: string }

let editJson: string | null = null;  // beim Bearbeiten: diese Einstellungen statt der zuletzt benutzten
let editPics: EditImage[] = [];
let saved: any = null;               // was das Fenster bei OK gespeichert hat

/** Ersetzt localStorage.getItem im load() der Generator-Fenster */
export function loadSettings(key: string): string | null {
  if (editJson !== null) return editJson;
  try { return localStorage.getItem(key); } catch { return null; }
}

/** Ersetzt localStorage.setItem beim OK der Generator-Fenster */
export function saveSettings(key: string, o: any) {
  saved = o;
  try { localStorage.setItem(key, JSON.stringify(o)); } catch { /* egal */ }
}

/** Neu zeichnen nach einer Änderung, die erst nach dem Einfügen kommt (z. B. Gravur-Fenster für ein Bild); setzt commands.ts */
let refresh: () => void = () => {};
export function setGenRefresh(fn: () => void) { refresh = fn; }
export function genRefresh() { refresh(); }

/** Lauf soll nicht bearbeitbar werden (hängt an etwas, das nicht zum Lauf gehört) */
export function forgetSettings() { saved = null; }

/** Gespeicherte Einstellungen abholen (nur einmal) */
export function takeSettings(): any {
  const s = saved;
  saved = null;
  return s;
}

/** Fenster mit diesen Werten öffnen – die Fenster lesen sie beim Öffnen (gleich, nicht später) */
export function withSettings(settings: Record<string, any>, pics: EditImage[], open: () => void) {
  editJson = JSON.stringify(settings);
  editPics = pics;
  try { open(); } finally { editJson = null; editPics = []; }
}

/**
 * Für Fenster, die erst gleich erscheinen (die Fenster in Rust laden ihren Teil nach): die Werte und Bilder des Bearbeitens
 * jetzt festhalten und beim späteren Öffnen wieder setzen – sonst öffnet das Fenster mit den zuletzt benutzten Werten und
 * ohne das Bild des alten Laufs (dessen Gravur-Einstellungen gingen verloren; gefunden von Andreas beim Puzzle)
 */
export function editContext(): <T>(fn: () => T) => T {
  const json = editJson, pics = editPics;
  return fn => {
    const oj = editJson, op = editPics;
    editJson = json; editPics = pics;
    try { return fn(); } finally { editJson = oj; editPics = op; }
  };
}

/** Beim Öffnen: Bilder des alten Laufs (sie liegen nur an den Formen) */
export function editImages(): EditImage[] { return editPics; }

/** Bild einer Form wieder als Datei-Inhalt. null = kein sauberes eingebettetes PNG/JPEG */
export function imageOfShape(s: any): EditImage | null {
  const src = s?.img?.src, m = typeof src === "string" ? /^data:image\/(png|jpeg);base64,([A-Za-z0-9+/=]+)$/.exec(src) : null;
  const pw = Number(s?.img?.pw), ph = Number(s?.img?.ph);
  if (!m || !(pw > 0) || !(ph > 0)) return null;
  const raw = atob(m[2]);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  const base = String(s.source || "image").replace(/\.[a-z0-9]+$/i, "").slice(0, 70);
  return { name: `${base}.${m[1] === "png" ? "png" : "jpg"}`, bytes, ratio: ph / pw, src };
}
