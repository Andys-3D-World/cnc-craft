/**
 * VERKNÜPFTE KOPIEN – nur in Rust (linkedcopies.rs, im Fenster als WebAssembly)
 *
 * Nachziehen nach jeder Änderung (sync), nach Rückgängig/Wiederholen (refresh), beim Neu-Erzeugen eines Generators
 * (relink) und beim Öffnen eines Projekts (clean). Rusts neue Fassung wird an Ort und Stelle übernommen (takeOver).
 *
 * Damit auch große Zeichnungen mit Bildern schnell bleiben, gehen lange Texte (Bilddaten, eingebettete Schriften …) nur
 * als kurze Platzhalter nach Rust und kommen danach wieder an ihren Platz; gleiche Texte bekommen denselben
 * Platzhalter (aus dem Inhalt gebildet), so sieht Rust beim Vergleich „vorher / jetzt“ dasselbe. Zahlen, die keine sind (NaN, unendlich), gehen
 * ebenso als Platzhalter hin und zurück. Antwortet Rust nicht, bleiben die Kopien so, wie sie sind, und das Fenster
 * meldet es – nichts wird halb übernommen.
 */
import { rustOnly } from "../wasm/rustNow.ts";
import { takeOver } from "../takeOver.ts";
import type { SyncResult } from "../linkedCopies.ts";

/** ab dieser Länge geht ein Text nur als Platzhalter nach Rust */
const LONG = 512;
const MARK = "\u0000cnc:";

/** 53-Bit-Prüfsumme eines Textes (cyrb53) – derselbe Text gibt immer dieselbe Marke, auch in einem anderen Auftrag */
function sum53(str: string): string {
  let h1 = 0xdeadbeef, h2 = 0x41c6ce57;
  for (let i = 0; i < str.length; i++) { const c = str.charCodeAt(i); h1 = Math.imul(h1 ^ c, 2654435761); h2 = Math.imul(h2 ^ c, 1597334677); }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return (4294967296 * (2097151 & h2) + (h1 >>> 0)).toString(36);
}
/** zuletzt gesehene lange Texte → Marke (Bilder ändern sich selten; so wird nicht bei jeder Änderung neu gerechnet) */
const seen = new Map<string, string>();

/**
 * Platzhalter für einen Auftrag: hin (pack) und zurück (unpack). Die Marke hängt nur vom Inhalt ab (Prüfsumme und
 * Länge), so bleibt Rusts Fingerabdruck einer Form (link.h) von Auftrag zu Auftrag derselbe.
 */
export class Holder {
  private texts = new Map<string, string>();
  pack<T>(v: T): T {
    if (v === undefined) return v;
    return JSON.parse(JSON.stringify(v, (_k, x) => {
      if (typeof x === "string" && (x.length > LONG || x.startsWith(MARK))) {
        let m = seen.get(x);
        if (m === undefined) {
          m = MARK + "s" + sum53(x) + "." + x.length;
          if (seen.size > 64) seen.clear();
          seen.set(x, m);
        }
        const had = this.texts.get(m);
        if (had !== undefined && had !== x) throw new Error("linked copies: two texts with the same mark");
        this.texts.set(m, x);
        return m;
      }
      if (typeof x === "number" && !Number.isFinite(x)) return MARK + "n" + String(x);
      return x;
    }));
  }
  unpack<T>(v: T): T {
    const back = (x: any): any => {
      if (typeof x === "string") {
        if (!x.startsWith(MARK)) return x;
        if (x[MARK.length] === "s") return this.texts.get(x) ?? x;
        if (x[MARK.length] === "n") return Number(x.slice(MARK.length + 1));
        return x;
      }
      if (Array.isArray(x)) return x.map(back);
      if (x && typeof x === "object") { const o: Record<string, unknown> = {}; for (const [k, y] of Object.entries(x)) o[k] = back(y); return o; }
      return x;
    };
    return back(v);
  }
}

/** wohin eine Meldung geht, wenn Rust nicht antwortet (linked.ts setzt die Konsole des Programms) */
let report: (key: string) => void = () => {};
export function setLinkReport(f: (key: string) => void) { report = f; }
/** f ausführen; antwortet Rust nicht, bleibt alles, wie es ist: Meldung und fallback */
function guarded<T>(what: string, fallback: T, f: () => T): T {
  try { return f(); } catch (e) { console.warn(`linked copies (${what}):`, e); report("link.noRust"); return fallback; }
}

const linkNow = <T>(job: Record<string, unknown>, ok: (r: any) => boolean): T =>
  rustOnly<T>("link_check", { job }, "link " + String(job.kind), (r: unknown) => r, ok);

/** Rusts Liste übernehmen: dieselben Formen → an Ort und Stelle (auch neben leeren Einträgen), sonst den Inhalt ersetzen */
function adopt(list: any[], got: unknown[]) {
  if (takeOver(list, got)) return;
  const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object";
  if (got.length === list.length && got.every((g, i) => (isObj(g) ? isObj(list[i]) && g.id === list[i].id : !isObj(list[i])))) {
    got.forEach((g, i) => {
      if (!isObj(g)) { list[i] = g; return; }
      const s = list[i];
      for (const k of Object.keys(s)) if (!(k in g)) delete s[k];
      Object.assign(s, g);
    });
    return;
  }
  list.splice(0, list.length, ...got);
}

/** Kopien nach einer Änderung nachziehen (before = die Zeichnung vorher als JSON-Text, wie history.ts sie hat) */
export function syncChecked(shapes: any[], before: string, others: any[][]): SyncResult {
  return guarded("sync", { changed: false, blocked: 0, orphaned: 0 }, () => syncNow(shapes, before, others));
}
function syncNow(shapes: any[], before: string, others: any[][]): SyncResult {
  const h = new Holder();
  const r = linkNow<{ shapes: unknown[]; res: SyncResult }>({ kind: "sync", shapes: h.pack(shapes), before: h.pack(JSON.parse(before)), others: h.pack(others) },
    x => !!x && Array.isArray(x.shapes) && !!x.res && typeof x.res.changed === "boolean" && Number.isFinite(x.res.blocked) && Number.isFinite(x.res.orphaned));
  const got = h.unpack(r.shapes);
  if (!takeOver(shapes, got)) throw new Error("link sync: Rust returned other shapes");
  return r.res;
}

/** Kopien in list nach ihren Originalen aus allen Listen richten – list darf eine der lists sein */
export function refreshChecked(list: any[], lists: any[][]): boolean {
  return guarded("refresh", false, () => refreshNow(list, lists));
}
function refreshNow(list: any[], lists: any[][]): boolean {
  const same = lists.indexOf(list), h = new Holder();
  const r = linkNow<{ list: unknown[]; changed: boolean }>({ kind: "refresh", same, lists: h.pack(lists), ...(same < 0 ? { list: h.pack(list) } : {}) },
    x => !!x && Array.isArray(x.list) && typeof x.changed === "boolean");
  if (!takeOver(list, h.unpack(r.list))) throw new Error("link refresh: Rust returned other shapes");
  return r.changed;
}

/** Generator neu erzeugt: Kopien der alten Teile zeigen die neuen. Rust bekommt genug neue Kennungen mit */
export function relinkChecked(lists: any[][], oldParts: any[], made: any[], newId: () => string): void {
  guarded("relink", undefined, () => relinkNow(lists, oldParts, made, newId));
}
function relinkNow(lists: any[][], oldParts: any[], made: any[], newId: () => string): void {
  const n = lists.reduce((s, l) => s + l.length, 0) + made.length;
  const ids = Array.from({ length: 2 * n + 16 }, newId), h = new Holder();
  const r = linkNow<unknown[][]>({ kind: "relink", lists: h.pack(lists), oldParts: h.pack(oldParts), made: h.pack(made), ids },
    x => Array.isArray(x) && x.length === lists.length && x.every(Array.isArray));
  h.unpack(r).forEach((l, i) => adopt(lists[i], l));
}

/** Verknüpfungen in einer Projektdatei aufräumen (an Ort und Stelle) */
export function cleanChecked(list: any[]): void {
  guarded("clean", undefined, () => cleanNow(list));
}
function cleanNow(list: any[]): void {
  const h = new Holder();
  const r = linkNow<unknown[]>({ kind: "clean", list: h.pack(list) }, x => Array.isArray(x));
  adopt(list, h.unpack(r));
}
