/**
 * NOCHMAL MIT DEM GENERATOR BEARBEITEN – die reine Logik (ohne Fenster, damit sie getestet werden kann)
 *
 * Jede Form aus einem Generator trägt `gen`: Kennung des Laufs, Art des Generators, Einstellungen und ein paar Merkmale.
 * Das liegt direkt an der Form und ist damit automatisch im Projekt, im Rückgängig-Verlauf und in der Zwischenablage.
 * Alte Projekte ohne `gen` funktionieren wie immer: Es gibt dann nur keinen Menü-Eintrag.
 *
 * Merkmale je Form: r = Rolle (Art, Bearbeitung, Anritzen, geschlossen – so wie der Generator sie gemacht hat),
 * f = Punktzahl + Länge (zeigt von Hand geänderte Punkte, ändert sich beim Drehen und Verschieben nicht),
 * p = ein bis zwei Bezugspunkte (zeigen, ob der ganze Lauf nur verschoben/gedreht oder Teile einzeln bewegt wurden).
 *
 * Alles aus `gen` kann aus einer fremden Projektdatei stammen: readGen prüft den Aufbau, sanitizeSettings die Einstellungen,
 * die Fenster prüfen die einzelnen Werte danach noch einmal in ihrem load().
 */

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

const MAX_SETTINGS = 32_000;   // Zeichen – sonst keine Bearbeitung (schützt auch vor riesigen Fremddaten)
const MAX_DEPTH = 5;
const BAD_KEYS = new Set(["__proto__", "constructor", "prototype"]);

/** Nur einfache JSON-Werte; alles andere fällt weg. null = unbrauchbar */
export function sanitizeSettings(v: any): Record<string, any> | null {
  const clean = (x: any, depth: number): any => {
    if (typeof x === "boolean") return x;
    if (typeof x === "number") return Number.isFinite(x) ? x : undefined;
    if (typeof x === "string") return x.slice(0, 4000);
    if (depth >= MAX_DEPTH || !x || typeof x !== "object") return undefined;
    if (Array.isArray(x)) return x.slice(0, 1000).map(q => clean(q, depth + 1)).filter(q => q !== undefined);
    const out: Record<string, any> = {};
    for (const k of Object.keys(x).slice(0, 200)) {
      if (BAD_KEYS.has(k)) continue;
      const c = clean(x[k], depth + 1);
      if (c !== undefined) out[k] = c;
    }
    return out;
  };
  if (!v || typeof v !== "object" || Array.isArray(v)) return null;
  const out = clean(v, 0);
  return JSON.stringify(out).length <= MAX_SETTINGS ? out : null;
}

/** Nur Felder, die es in den Standardwerten gibt, und nur mit deren Datentyp */
export function matchDefaults<T extends Record<string, any>>(def: T, raw: any): Partial<T> {
  const out: Record<string, any> = {};
  if (!raw || typeof raw !== "object") return out as Partial<T>;
  for (const k of Object.keys(def)) {
    const d = def[k], v = raw[k];
    if (typeof d === "number") { if (typeof v === "number" && Number.isFinite(v)) out[k] = v; }
    else if (typeof d === "string") { if (typeof v === "string") out[k] = v.slice(0, 4000); }
    else if (typeof d === "boolean") { if (typeof v === "boolean") out[k] = v; }
    else if (Array.isArray(d)) { if (Array.isArray(v)) out[k] = v; }
  }
  return out as Partial<T>;
}

const nums = (a: any): number[] => (Array.isArray(a) ? a.filter(x => typeof x === "number" && Number.isFinite(x)) : []);

/** `gen` einer Form prüfen; null = keine oder kaputte Daten */
export function readGen(shape: any): GenInfo | null {
  const g = shape?.gen;
  if (!g || typeof g !== "object") return null;
  if (typeof g.id !== "string" || !g.id || g.id.length > 40) return null;
  if (typeof g.type !== "string" || !g.type || g.type.length > 40) return null;
  if (!Number.isInteger(g.i) || !Number.isInteger(g.n) || g.i < 0 || g.n < 1 || g.n > 200_000) return null;
  const s = sanitizeSettings(g.s);
  if (!s) return null;
  return { id: g.id, type: g.type, i: g.i, n: g.n, s, g: typeof g.g === "string" ? g.g : undefined,
    r: typeof g.r === "string" ? g.r : "", f: nums(g.f), p: nums(g.p) };
}

/** Rolle einer Form, so wie der Generator sie gemacht hat */
export function roleOf(s: any): string {
  return [s.type, s.millingMode, s.isScore ? 1 : 0, s.closed ? 1 : 0].join("|");
}

// Kennzeichnen (tagRun), Prüfen (checkRun), Einstellungen übertragen (carrySettings) und Ersetzen (replaceRun) rechnet nur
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
