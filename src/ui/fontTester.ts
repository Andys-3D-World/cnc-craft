/**
 * SCHRIFTEN: der eigene Text in jeder Schrift, mit Filtern, Favoriten, eigenen Dateien und der Prüfung „Passt der Fräser?“.
 * Ein Klick nimmt die Schrift für den nächsten Text. Alles ohne Internet.
 * Schriftnamen kommen aus dem System bzw. aus Dateien: nur über textContent einsetzen.
 */
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { icon } from "./icons";
import { t, keysWithPrefix } from "../i18n/i18n";
import { addFontFiles, BUNDLED, customFontNames, fontFavs, FontCat, loadUserFont, previewFamily, removeUserFont, resolveFont, SINGLE_LINE_FONT, systemFonts, toggleFontFav, userFontList, userFontsReady } from "../editor/fonts";
import { largestTool, minHeight } from "../editor/fontFit";
import { setNextTextFont } from "../editor/textTool";
import { getTools } from "../toolLibrary";
import { loadRustUi } from "../rustUi";

/** so many font measurements per run are also done by Rust to compare (calcops.rs) */

const KEY = "cnc_craft_font_test";
type Source = "bundled" | "system" | "custom";
interface Entry { family: string; source: Source; cat?: FontCat; noPl?: boolean }
const CATS: FontCat[] = ["sans", "serif", "script", "stencil", "display", "mono", "single"];
const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]!));

/** Verhältnis Werkzeug-Ø (Pixel) zu Großbuchstaben-Höhe, je Schrift und Text gemerkt. -1 = Einzellinie oder nicht messbar */
const fitCache = new Map<string, { tool: number; cap: number } | null>();
async function measure(family: string, text: string): Promise<{ tool: number; cap: number } | null> {
  const sample = text.replace(/\s+/g, " ").trim().slice(0, 14) || "Hamburg", key = family + "\n" + sample, had = fitCache.get(key);
  if (had !== undefined) return had;
  let r: { tool: number; cap: number } | null = null;
  try {
    const f = await resolveFont(family, false, false);
    if (!f.missing && !f.singleLine) {
      await document.fonts.load(`100px "${f.css}"`);
      const cv = document.createElement("canvas"), px = 150;
      let ctx = cv.getContext("2d", { willReadFrequently: true })!;
      ctx.font = `${px}px "${f.css}"`;
      const m = ctx.measureText(sample);
      const w = Math.min(2400, Math.ceil(m.width + px)), h = Math.ceil(px * 2.2);
      cv.width = w; cv.height = h;
      ctx = cv.getContext("2d", { willReadFrequently: true })!;
      ctx.font = `${px}px "${f.css}"`;
      ctx.fillText(sample, px / 2, px * 1.45);
      const d = ctx.getImageData(0, 0, w, h).data, mask = new Uint8Array(w * h);
      for (let i = 0; i < mask.length; i++) mask[i] = d[i * 4 + 3] > 127 ? 1 : 0;
      // den größten Fräser sucht nur Rust (calcops.rs, im Fenster als WebAssembly)
      const tool = largestTool(mask, w, h);
      const cap = ctx.measureText("H").actualBoundingBoxAscent;
      if (tool > 0 && cap > 0) r = { tool, cap };
    }
  } catch { /* nicht messbar */ }
  fitCache.set(key, r);
  return r;
}

type Opts = { text: string; cols: number; size: number; filled: boolean; cat: "" | FontCat; src: "" | Source; show: "all" | "fav"; pl: boolean; fit: boolean; d: number; h: number };
type FBtn = { v: string; label: string; n: number; on: boolean };
type Groups = { show: FBtn[]; cat: FBtn[]; src: FBtn[] };

function loadOpts(): Opts {
  let saved: any = {};
  try { saved = JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch { /* egal */ }
  const dias = [...new Set(getTools().filter(x => x.type === "endmill" || x.type === "ball" || x.type === "bullnose").map(x => x.diameter))].filter(d => d > 0).sort((a, b) => a - b);
  return { text: String(saved.text || t("ft.sample")), cols: Math.min(6, Math.max(1, Number(saved.cols) || 2)), size: Math.min(90, Math.max(14, Number(saved.size) || 34)), filled: saved.filled !== false,
    cat: "", src: "", show: "all", pl: false, fit: false, d: Number(saved.d) > 0 ? Number(saved.d) : dias[0] ?? 3, h: Number(saved.h) > 0 ? Number(saved.h) : 30 };
}
const keepOpts = (o: Opts, text: string) => { try { localStorage.setItem(KEY, JSON.stringify({ text, cols: o.cols, size: o.size, filled: o.filled, d: o.d, h: o.h })); } catch { /* egal */ } };
/** alle Schriften: eigene, mitgelieferte, System (jede nur einmal) */
function entries(sys: string[]): Entry[] {
  const known = new Set<string>(), out: Entry[] = [];
  const put = (e: Entry) => { if (!known.has(e.family)) { known.add(e.family); out.push(e); } };
  customFontNames().forEach(f => put({ family: f, source: "custom" }));
  BUNDLED.forEach(b => put({ family: b.family, source: "bundled", cat: b.cat, noPl: b.noPl }));
  sys.forEach(f => put({ family: f, source: "system" }));
  return out;
}
function matches(o: Opts, search: string, e: Entry, favs: Set<string>, skip = "") {
  const q = search.trim().toLowerCase();
  return (!q || e.family.toLowerCase().includes(q)) && (skip === "show" || o.show !== "fav" || favs.has(e.family)) && (skip === "cat" || !o.cat || e.cat === o.cat)
    && (skip === "src" || !o.src || e.source === o.src) && (!o.pl || (e.source === "bundled" && !e.noPl));
}
/** Filterknöpfe mit Anzahl (leere Knöpfe fallen weg, außer „alle“, Favoriten und der gewählte) */
function groups(o: Opts, search: string, sys: string[]): Groups {
  const list = entries(sys), favs = fontFavs();
  const box = (key: "show" | "cat" | "src", items: [string, string][], count: (v: string) => number) => {
    const out: FBtn[] = [];
    for (const [v, label] of items) {
      const n = count(v);
      if (!n && v && v !== "fav" && o[key] !== v) continue;
      out.push({ v, label, n, on: o[key] === v });
    }
    return out;
  };
  const base = (skip: string) => list.filter(e => matches(o, search, e, favs, skip));
  const s0 = base("show"), c0 = base("cat"), r0 = base("src");
  return {
    show: box("show", [["all", t("ft.all")], ["fav", "★ " + t("ft.favs")]], v => (v === "fav" ? s0.filter(e => favs.has(e.family)).length : s0.length)),
    cat: box("cat", [["", t("ft.all")], ...CATS.map(c => [c, t("text.cat." + c)] as [string, string])], v => (v ? c0.filter(e => e.cat === v).length : c0.length)),
    src: box("src", [["", t("ft.all")], ["bundled", t("text.fontBundled")], ["custom", t("text.fontCustom")], ["system", t("text.fontSystem")]], v => (v ? r0.filter(e => e.source === v).length : r0.length)),
  };
}
const subOf = (f: Entry) => (f.source === "bundled" ? t("text.cat." + f.cat) : t(f.source === "custom" ? "text.fontCustom" : "text.fontSystem"));
/** „Passt der Fräser?“ für eine Schrift: Text unter dem Namen, Klasse, ob sie bleibt */
async function fitOf(o: Opts, f: Entry, text: string) {
  const m = await measure(f.family, text);
  const single = f.family === SINGLE_LINE_FONT, hMin = m ? minHeight(o.d, m.tool, m.cap) : Infinity, ok = single || hMin <= o.h;
  return { text: single ? t("ft.fitSingle") : m ? t("ft.fitFrom", { d: o.d, h: hMin < 10 ? hMin.toFixed(1) : Math.ceil(hMin) }) : "", cls: ok ? "ft-ok" : "ft-no", ok };
}
/** eigene Schriftdateien wählen und aufnehmen; true = neue Schriften da, null = abgebrochen oder Fehler (dann bleibt alles) */
async function addFonts(log: (s: string) => void): Promise<boolean | null> {
  try {
    const sel = await open({ multiple: true, directory: false, title: t("ft.add"), filters: [{ name: t("text.fontFileFilter"), extensions: ["ttf", "otf", "woff", "woff2", "zip"] }] });
    if (!sel) return null;
    const files: { name: string; data: Uint8Array }[] = [];
    for (const p of Array.isArray(sel) ? sel : [sel]) files.push({ name: String(p), data: await readFile(String(p)) });
    const r = await addFontFiles(files);
    log(t("ft.added", { n: r.names.length }) + (r.bad ? " " + t("ft.addedBad", { n: r.bad }) : ""));
    return r.names.length > 0;
  } catch (e) { log(t("text.fontLoadError", { e: String(e) })); return null; }
}

export function openFontTester(log: (s: string) => void) {
  void loadRustUi().then(ui => openFontTesterRust(ui, log));
}

/** Rust zeichnet Leiste, Filter und Kacheln; Schriften laden, messen und wählen bleibt hier */
function openFontTesterRust(ui: any, log: (s: string) => void) {
  document.getElementById("font-test-overlay")?.remove();
  const o = loadOpts();
  let sys: string[] = [], run = 0, search = "", list: Entry[] = [], open = true, left = 0;
  let cb: ((json: string) => void) | null = null;
  const tell = (m: object) => cb?.(JSON.stringify(m));
  const count = () => tell({ count: t("ft.count", { n: left }) });
  let obs: IntersectionObserver | null = null;
  const show = async (me: number, i: number) => {
    const f = list[i];
    if (!f || me !== run) return;
    const uf = f.source === "custom" ? userFontList().find(x => x.name === f.family) : undefined;
    if (uf) { try { await loadUserFont(uf); } catch { /* Ersatzschrift */ } }
    if (me !== run) return;
    tell({ tile: { gen: me, i, font: previewFamily(f.family, f.source) } });
    if (!o.fit) return;
    await new Promise(r => setTimeout(r));
    const r = await fitOf(o, f, o.text);
    if (me !== run) return;
    tell({ tile: { gen: me, i, fit: r.text, cls: r.cls, gone: !r.ok } });
    if (!r.ok) { left--; count(); }
  };
  const render = () => {
    const me = ++run, favs = fontFavs();
    list = entries(sys).filter(e => matches(o, search, e, favs));
    left = list.length;
    obs?.disconnect();
    tell({ render: { gen: me, groups: groups(o, search, sys), sample: o.text || " ", count: t("ft.count", { n: left }),
      tiles: list.map(f => ({ family: f.family, sub: subOf(f), fav: favs.has(f.family), del: f.source === "custom" && userFontList().some(x => x.name === f.family) })) } });
    keepOpts(o, o.text);
    // Kacheln stehen erst nach dem Zeichnen von Rust im Fenster
    setTimeout(() => {
      if (me !== run || !open) return;
      if (o.fit) { void (async () => { for (let i = 0; i < list.length; i++) { if (me !== run || !open) return; await show(me, i); } })(); return; }
      const grid = document.querySelector("#font-test-overlay #ft-grid");
      if (!grid) return;
      const at = new Map<Element, number>();
      obs = new IntersectionObserver(es => { for (const e of es) if (e.isIntersecting) { obs?.unobserve(e.target); void show(me, at.get(e.target) ?? -1); } }, { root: grid, rootMargin: "250px" });
      grid.querySelectorAll<HTMLElement>(".ft-tile").forEach((x, i) => { at.set(x, i); obs!.observe(x); });
    });
  };
  let timer = 0;
  const later = () => { clearTimeout(timer); timer = window.setTimeout(() => { if (open) render(); }, 150); };
  const close = () => { open = false; run++; clearTimeout(timer); obs?.disconnect(); ui.close_font_tester(); };
  const texts = Object.fromEntries([...keysWithPrefix("ft."), "text.fontSearch", "upd.close", "lathe.remove"].map(k => [k, t(k)]));
  ui.open_font_tester(JSON.stringify(texts), JSON.stringify({ text: o.text, cols: o.cols, size: o.size, filled: o.filled, d: String(o.d), h: String(o.h), head: icon("text", 20) + esc(t("ft.title")) }), {
    bind: (f: (json: string) => void) => { cb = f; },
    start: () => {
      render();
      userFontsReady.then(() => { if (open) render(); });
      systemFonts().then(m => { if (!open) return; sys = [...m.keys()].sort((a, b) => a.localeCompare(b)); render(); }).catch(() => { /* ohne Systemschriften geht es auch */ });
    },
    text: (v: string) => { o.text = v; later(); },
    search: (v: string) => { search = v; later(); },
    cols: (v: string) => { o.cols = Number(v); keepOpts(o, o.text); },
    size: (v: string) => { o.size = Number(v); keepOpts(o, o.text); },
    fill: (on: boolean) => { o.filled = on; keepOpts(o, o.text); },
    pl: (on: boolean) => { o.pl = on; render(); },
    fit: (on: boolean) => { o.fit = on; render(); },
    num: (k: string, v: string) => { const x = parseFloat(v); if ((k === "d" || k === "h") && x > 0) { o[k] = x; if (o.fit) later(); else keepOpts(o, o.text); } },
    filter: (key: string, v: string) => { if (key === "show" || key === "cat" || key === "src") { (o as any)[key] = v; render(); } },
    star: (i: number) => {
      const f = list[i];
      if (!f) return;
      const on = toggleFontFav(f.family);
      tell({ tile: { gen: run, i, fav: on }, groups: groups(o, search, sys) });
    },
    del: async (i: number) => {
      const f = list[i], uf = f && userFontList().find(x => x.name === f.family);
      if (!f || !uf || !window.confirm(t("ft.confirmRemove", { font: f.family }))) return;
      try { await removeUserFont(uf); } catch (err) { log(`${t("log.error")} ${err}`); }
      if (open) render();
    },
    pick: (i: number) => { const f = list[i]; if (!f) return; setNextTextFont(f.family); log(t("ft.picked", { font: f.family })); close(); },
    add: async () => {
      const r = await addFonts(log);
      if (r === null || !open) return;
      if (r) { o.src = "custom"; o.cat = ""; o.show = "all"; search = ""; tell({ search: "" }); }
      render();
    },
    close,
  });
}
