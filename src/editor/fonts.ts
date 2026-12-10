/**
 * SCHRIFTEN für das Text-Werkzeug
 *
 * Drei Quellen:
 *   1. Mitgeliefert – freie Schriften (SIL OFL / Apache 2.0) in public/fonts/, Lizenzen liegen daneben
 *   2. System       – jede installierte Schrift; Rust (fonts.rs) listet sie und liefert die Datei
 *   3. Eigene Dateien – .ttf/.otf/.woff oder eine ZIP; Rust (user_fonts.rs) bewahrt sie dauerhaft auf
 *
 * Jede geladene Schrift wird unter einem eigenen, harmlosen Namen ("cncc-…") als FontFace
 * angemeldet. So malt das Text-Werkzeug genau diese Datei – egal, was die WebView selbst kennt.
 * "Relief SingleLine" ist eine Einzellinien-Schrift (SVG-Schrift mit offenen Linien) und wird
 * nicht gemalt, sondern direkt in Linien umgewandelt (singleLine.ts).
 */
import { invoke } from "@tauri-apps/api/core";
import { isFontBytes, pickFromZip, readFontInfo } from "./fontFile";
import { unzipFiles } from "../zipRead";
import { rustOnly } from "../wasm/rustNow.ts";

export type FontCat = "sans" | "serif" | "script" | "stencil" | "display" | "mono" | "single";

interface Bundled {
  family: string;
  cat: FontCat;
  file: string;          // unter /fonts/
  bold?: string;         // eigene Fett-Datei
  variable?: boolean;    // variable Schrift (enthält alle Gewichte)
  apache?: boolean;      // Apache-Lizenz (LICENSE.txt) statt OFL (OFL.txt)
  noPl?: boolean;        // ohne polnische Buchstaben
}

export const SINGLE_LINE_FONT = "Relief SingleLine";
export const FALLBACK_FONT = "Open Sans";

/** Die mitgelieferten Schriften (Tabelle in Rust, src-wasm/fonttable.rs; wird einmal geholt, nicht beim Laden der Datei) */
let bundled: Bundled[] | null = null;
export const bundledFonts = (): Bundled[] => bundled ??= rustOnly<Bundled[]>("table", { name: "fonts" }, "fonts");


/** Allgemeine CSS-Namen – die WebView kennt sie immer */
const GENERIC = new Set(["sans-serif", "serif", "monospace", "cursive", "fantasy", "system-ui"]);

export interface SysFace { family: string; style: string; weight: number; italic: boolean; path: string; index: number; }

/** Ergebnis von resolveFont: welcher Name gemalt wird, oder ob die Schrift fehlt */
export interface ResolvedFont {
  css: string;           // interner Name für ctx.font
  missing: boolean;      // gewünschte Schrift nicht da -> Ersatzschrift
  singleLine: boolean;
}

let counter = 0;
const nextName = () => `cncc-${++counter}`;
const registered = new Map<string, string>(); // Schlüssel (Quelle+Schnitt) -> interner Name
const customFonts = new Set<string>();          // eigene Dateien (Name)
let sysPromise: Promise<Map<string, SysFace[]>> | null = null;

export function customFontNames(): string[] { return [...new Set([...userFonts.map(f => f.name), ...customFonts])]; }

/** Dauerhaft gespeicherte eigene Schriften (user_fonts.rs) */
export interface UserFont { id: string; name: string; alias: string; size: number }
let userFonts: UserFont[] = [];
export const FONTS_CHANGED = "cnc-fonts-changed";
export const userFontList = (): UserFont[] => userFonts.slice();
/** Beim Start: Verzeichnis lesen (die Dateien selbst erst bei Bedarf) */
export const userFontsReady: Promise<void> = (async () => {
  try { const l = await invoke<UserFont[]>("user_fonts"); if (Array.isArray(l)) userFonts = l; } catch { /* im Browser ohne Tauri: nur bis zum Neustart */ }
})();
const findUser = (name: string) => { const l = name.toLowerCase(); return userFonts.find(f => f.name.toLowerCase() === l) ?? userFonts.find(f => f.alias.toLowerCase() === l); };
const loading = new Map<string, Promise<string>>();
/** gespeicherte Schrift laden und anmelden; liefert den internen Namen */
export function loadUserFont(f: UserFont): Promise<string> {
  const key = "u:" + f.name, have = registered.get(key);
  if (have) return Promise.resolve(have);
  let p = loading.get(key);
  if (!p) {
    p = (async () => { const n = nextName(), data = await invoke<ArrayBuffer>("user_font_data", { id: f.id }); await addFace(key, n, data, { weight: readFontInfo(new Uint8Array(data))?.variable ? "100 900" : "400" }); return n; })();
    p.catch(() => loading.delete(key));
    loading.set(key, p);
  }
  return p;
}
export async function removeUserFont(f: UserFont): Promise<void> {
  await invoke("user_font_remove", { id: f.id });
  userFonts = userFonts.filter(x => x.id !== f.id);
  window.dispatchEvent(new Event(FONTS_CHANGED));
}
/** Dateien (Schriften oder ZIP) hinzufügen. Ergebnis: Namen der neuen Schriften und wie viele Dateien keine Schrift waren */
export async function addFontFiles(files: { name: string; data: Uint8Array }[]): Promise<{ names: string[]; bad: number }> {
  const names: string[] = [];
  let bad = 0;
  for (const f of files) {
    if (/\.zip$/i.test(f.name)) {
      try {
        const list: string[] = [];
        await unzipFiles(f.data, n => { list.push(n); return false; });
        const want = new Set(pickFromZip(list)), got = await unzipFiles(f.data, n => want.has(n));
        if (!got.length) bad++;
        for (const g of got) { try { names.push(await addCustomFont(g.name, g.data.slice().buffer as ArrayBuffer)); } catch { bad++; } }
      } catch { bad++; }
    } else { try { names.push(await addCustomFont(f.name, f.data.slice().buffer as ArrayBuffer)); } catch { bad++; } }
  }
  window.dispatchEvent(new Event(FONTS_CHANGED));
  return { names: [...new Set(names)], bad };
}
/** Favoriten (Namen) */
const FAV_KEY = "cnc_craft_font_favs";
export function fontFavs(): Set<string> { try { const l = JSON.parse(localStorage.getItem(FAV_KEY) || "[]"); return new Set(Array.isArray(l) ? l.filter((x: any) => typeof x === "string").slice(0, 500) : []); } catch { return new Set(); } }
export function toggleFontFav(name: string): boolean {
  const s = fontFavs(), on = !s.has(name);
  if (on) s.add(name); else s.delete(name);
  try { localStorage.setItem(FAV_KEY, JSON.stringify([...s])); } catch { /* egal */ }
  return on;
}

/** Systemschriften (einmal suchen, dann aus dem Speicher). refresh = neu suchen */
export function systemFonts(refresh = false): Promise<Map<string, SysFace[]>> {
  if (!sysPromise || refresh) {
    sysPromise = invoke<SysFace[]>("system_fonts")
      .then(list => {
        const m = new Map<string, SysFace[]>();
        for (const f of list) {
          const arr = m.get(f.family);
          if (arr) arr.push(f); else m.set(f.family, [f]);
        }
        return m;
      })
      .catch(() => new Map<string, SysFace[]>()); // im Browser ohne Tauri: keine Systemschriften
  }
  return sysPromise;
}

async function addFace(key: string, family: string, src: string | ArrayBuffer, desc: FontFaceDescriptors) {
  const face = new FontFace(family, src, desc);
  await face.load();
  document.fonts.add(face);
  registered.set(key, family);
}

/** Mitgelieferte Schrift laden */
async function bundledFont(b: Bundled, bold: boolean): Promise<string> {
  const key = "b:" + b.family;
  let name = registered.get(key);
  if (!name) {
    name = nextName();
    await addFace(key, name, `url("/fonts/${b.file}")`, { weight: b.variable ? "100 900" : "400" });
  }
  if (bold && b.bold && !registered.has(key + ":bold")) {
    await addFace(key + ":bold", name, `url("/fonts/${b.bold}")`, { weight: "700" });
  }
  return name;
}

/** Den Schnitt einer Systemschrift holen, der am besten zu Fett/Kursiv passt */
async function systemFont(faces: SysFace[], bold: boolean, italic: boolean): Promise<string> {
  const want = bold ? 700 : 400;
  const score = (f: SysFace) => Math.abs(f.weight - want) + (f.italic === italic ? 0 : 1000);
  const best = faces.slice().sort((a, b) => score(a) - score(b))[0];
  const famKey = "s:" + best.family;
  let name = registered.get(famKey);
  if (!name) { name = nextName(); registered.set(famKey, name); }
  const key = `${famKey}:${best.path}#${best.index}`;
  if (!registered.has(key)) {
    const data = await invoke<ArrayBuffer>("system_font_data", { path: best.path, index: best.index });
    // Alle Schnitte einer Familie unter einem Namen: die WebView sucht dann selbst den passenden aus
    await addFace(key, name, data, { weight: String(best.weight), style: best.italic ? "italic" : "normal" });
  }
  return name;
}

/** Eigene Schriftdatei anmelden und dauerhaft aufbewahren (Name aus der Schrift, sonst Dateiname). Wirft, wenn es keine Schrift ist */
export async function addCustomFont(fileName: string, data: ArrayBuffer): Promise<string> {
  const base = fileName.replace(/^.*[\\/]/, "").replace(/\.[^.]+$/, "").trim() || "Font";
  const bytes = new Uint8Array(data);
  if (!isFontBytes(bytes)) throw new Error("no-font");
  const i = readFontInfo(bytes);
  let name = i?.family ? i.family + (i.style && !/^regular$/i.test(i.style) ? " " + i.style : "") : base;
  if (bundledFonts().some(b => b.family.toLowerCase() === name.toLowerCase())) name += " 2"; // mitgeliefert hat denselben Namen: auseinanderhalten
  // zuerst laden: was der Browser nicht zeigen kann, wird auch nicht gespeichert
  const css = nextName();
  await addFace("new:" + css, css, data.slice(0), { weight: i?.variable ? "100 900" : "400" });
  try {
    const f = await invoke<UserFont>("user_font_add", bytes, { headers: { "font-name": encodeURIComponent(name), "font-alias": encodeURIComponent(base) } });
    if (!userFonts.some(x => x.id === f.id)) userFonts.push(f);
    registered.set("u:" + f.name, css);
    return f.name;
  } catch { // ohne Speicher (Browser, voll): gilt bis zum Neustart
    registered.set("u:" + name, css);
    registered.set("u:" + base, css);
    customFonts.add(name);
    return name;
  }
}

/**
 * Schrift zum Malen bereitstellen. Fehlt sie, kommt die Ersatzschrift (missing = true).
 */
export async function resolveFont(family: string, bold: boolean, italic: boolean): Promise<ResolvedFont> {
  const f = family.trim();
  const low = f.toLowerCase();
  if (GENERIC.has(low)) return { css: f, missing: false, singleLine: false };
  if (low === SINGLE_LINE_FONT.toLowerCase()) return { css: "", missing: false, singleLine: true };
  try {
    const b = bundledFonts().find(x => x.family.toLowerCase() === low);
    if (b) return { css: await bundledFont(b, bold), missing: false, singleLine: false };
    await userFontsReady;
    const uf = findUser(f);
    if (uf) return { css: await loadUserFont(uf), missing: false, singleLine: false };
    const cu = registered.get("u:" + f);
    if (cu) return { css: cu, missing: false, singleLine: false };
    const sys = await systemFonts();
    const faces = sys.get(f) ?? [...sys.entries()].find(([k]) => k.toLowerCase() === low)?.[1];
    if (faces?.length) return { css: await systemFont(faces, bold, italic), missing: false, singleLine: false };
  } catch { /* Datei kaputt oder nicht lesbar -> Ersatzschrift */ }
  const fb = bundledFonts().find(x => x.family === FALLBACK_FONT)!;
  try { return { css: await bundledFont(fb, bold), missing: true, singleLine: false }; }
  catch { return { css: "sans-serif", missing: true, singleLine: false }; }
}

/** CSS-Schriftname, mit dem die Auswahl einen Schriftnamen in seiner eigenen Schrift zeigt */
export function previewFamily(family: string, source: "bundled" | "system" | "custom"): string {
  if (source === "bundled") {
    const b = bundledFonts().find(x => x.family === family);
    if (!b) return "sans-serif";
    const key = "pv:" + b.family;
    let name = registered.get(key);
    if (!name) {
      name = nextName();
      // Ohne load(): die WebView lädt die Datei erst, wenn der Name sichtbar wird
      document.fonts.add(new FontFace(name, `url("/fonts/${b.file}")`, { weight: b.variable ? "100 900" : "400" }));
      registered.set(key, name);
    }
    return `"${name}", sans-serif`;
  }
  if (source === "custom") {
    const n = registered.get("u:" + family);
    return n ? `"${n}", sans-serif` : "sans-serif";
  }
  // Systemschrift: die WebView kennt installierte Schriften meist schon beim Namen
  return `"${family.replace(/["\\]/g, "")}", sans-serif`;
}
