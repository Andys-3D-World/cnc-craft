// Stand-in for the browser pieces the single-line font needs in node tests (src/editor/singleLine.ts): DOMParser for the
// few elements of the SVG font (font, font-face, glyph, hkern; attributes with &#x…; characters) and fetch for the font
// file in public/fonts. Checked once in the preview: the browser's DOMParser gives the same lines for all test texts.
import { readFileSync } from "node:fs";

const G = globalThis as any;
const unescape = (v: string) => v.replace(/&(#x[0-9a-f]+|#\d+|amp|lt|gt|quot|apos);/gi, (m, e: string) =>
  e[0] === "#" ? String.fromCodePoint(e[1].toLowerCase() === "x" ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10))
    : ({ amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" } as Record<string, string>)[e.toLowerCase()] ?? m);
class MiniEl {
  name: string;
  attrs: Map<string, string>;
  constructor(name: string, attrs: Map<string, string>) { this.name = name; this.attrs = attrs; }
  getAttribute(k: string) { return this.attrs.has(k) ? this.attrs.get(k)! : null; }
}
class MiniDoc {
  els: MiniEl[] = [];
  constructor(text: string) {
    const body = text.replace(/<!--[\s\S]*?-->/g, "").replace(/<metadata>[\s\S]*?<\/metadata>/g, "");
    for (const m of body.matchAll(/<([a-zA-Z][\w-]*)([^>]*?)\/?>/g)) {
      const attrs = new Map<string, string>();
      for (const a of m[2].matchAll(/([\w:-]+)\s*=\s*("([^"]*)"|'([^']*)')/g)) attrs.set(a[1], unescape((a[3] ?? a[4]).replace(/[\n\r\t]/g, " ")));
      this.els.push(new MiniEl(m[1], attrs));
    }
  }
  querySelector(n: string) { return this.els.find(e => e.name === n) ?? null; }
  querySelectorAll(n: string) { return this.els.filter(e => e.name === n); }
}
G.DOMParser ??= class { parseFromString(text: string) { return new MiniDoc(text); } };
const fontDir = new URL("../public/fonts/", import.meta.url);
const realFetch = G.fetch;
G.fetch = async (url: string) => String(url).startsWith("/fonts/") ? { text: async () => readFileSync(new URL(String(url).slice(7), fontDir), "utf8") } : realFetch(url);
