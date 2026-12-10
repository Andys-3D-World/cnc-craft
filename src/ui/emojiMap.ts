/**
 * EMOJI → EIGENE SYMBOLE
 *
 * Bunte System-Emojis sehen auf Windows, Mac und Linux jedes Mal anders aus und passen nicht zur Oberfläche. In allen Texten bleiben sie
 * als einfache Zeichen stehen (auch in den Übersetzungen); beim Anzeigen ersetzt ui/emojiIcons.ts sie durch das passende Symbol aus icons.ts.
 * Schlichte Textzeichen (Pfeile, ✓, ✕, ▲ …) gehören zur Schrift und bleiben.
 *
 * Nur das Zerlegen, ohne Oberfläche (Tests: tests/emojiMap.test.ts).
 */
import { rustNow } from "../wasm/rustNow.ts";

// Die Zuordnung (Emoji → Symbolname, Farben) steht in Rust (src-wasm/emojimap.rs) und wird beim ersten Gebrauch geholt
// (nicht beim Laden der Datei: dann ist das WebAssembly noch nicht da).
type Table = { icons: Record<string, string>; colors: Record<string, string> };
let table: Table | null = null;
let re: RegExp | null = null;
/** Tabelle aus Rust; null = WebAssembly noch nicht geladen (dann wird nichts gemerkt) */
const tbl = (): Table | null => table ??= rustNow<Table>("table", { name: "emoji" });

/** Emoji-Zeichen → Name des Symbols (leer, solange das WebAssembly fehlt) */
export const emojiIcons = (): Record<string, string> => tbl()?.icons ?? {};

/** Symbole, die ihre Bedeutung über die Farbe mittragen; alle anderen nehmen die Textfarbe an */
export const iconColors = (): Record<string, string> => tbl()?.colors ?? {};

// Emoji-Zeichen samt dem unsichtbaren „bunt anzeigen“-Zusatz (U+FE0F); Doppelzeichen wie 〰️ gehören zusammen
const regex = (t: Table): RegExp => re ??= new RegExp(`(${Object.keys(t.icons).join("|")})️?`, "gu");

export type Piece = { text: string } | { icon: string };

/** Text in Textstücke und Symbole zerlegen. null = nichts zu ersetzen (der häufigste Fall, muss schnell sein) */
export function splitEmoji(s: string): Piece[] | null {
  const t = tbl();
  if (!t) return null;
  const RE = regex(t);
  RE.lastIndex = 0;
  if (!RE.test(s)) return null;
  RE.lastIndex = 0;
  const out: Piece[] = [];
  let at = 0;
  for (const m of s.matchAll(RE)) {
    if (m.index > at) out.push({ text: s.slice(at, m.index) });
    out.push({ icon: t.icons[m[1]] });
    at = m.index + m[0].length;
  }
  if (at < s.length) out.push({ text: s.slice(at) });
  return out;
}

/** Für Stellen ohne Symbole (Auswahllisten, Platzhalter): Emoji und den Abstand dahinter einfach weglassen */
export function stripEmoji(s: string): string {
  const p = splitEmoji(s);
  if (!p) return s;
  return p.map(q => ("text" in q ? q.text : "\u0000")).join("").replace(/\u0000\s*/g, "").replace(/\s+\u0000/g, "").trim();
}
