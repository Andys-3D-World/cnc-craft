/**
 * G-CODE NACHSCHLAGEN (ohne Oberfläche): welche Befehle es gibt, welche GRBL kennt und wie eine Zeile eingefärbt wird.
 * Die Texte stehen in den Sprachdateien unter „gref.<Kennung>“.
 *
 * Stand GRBL 1.1:  yes = kennt GRBL   conv = kennt GRBL nicht, CNC Craft wandelt es um oder hält selbst an
 *                  no = kennt GRBL nicht (grblHAL, FluidNC oder große Steuerungen können manches davon)
 *
 * Die Befehlsliste selbst steht in Rust (src-wasm/gcoderef.rs); hier bleibt das Einfärben der Zeilen.
 */
import { rustNow, rustOnly } from "./wasm/rustNow.ts";

export type RefSupport = "yes" | "conv" | "no";
export interface RefEntry { id: string; code: string; group: "move" | "plane" | "pos" | "cycle" | "tool" | "m" | "word"; support: RefSupport; example?: string }

// Die Befehlsliste steht in Rust (src-wasm/gcoderef.rs) und wird beim ersten Gebrauch geholt (nicht beim Laden der Datei:
// dann ist das WebAssembly noch nicht da).
let list: RefEntry[] | null = null;
let codes: Map<string, RefEntry> | null = null;
/** Alle Befehle des Nachschlagefensters */
export const gcodeRefList = (): RefEntry[] => list ??= rustOnly<RefEntry[]>("table", { name: "gcodeRef" }, "gcodeRef");
/** Nur zum Einfärben: ohne Liste (WebAssembly noch nicht da) gibt es einfach keine Erklärung zum Wort */
function byCode(): Map<string, RefEntry> {
  if (codes) return codes;
  const l = list ?? rustNow<RefEntry[]>("table", { name: "gcodeRef" });
  if (!l) return new Map();
  list = l;
  return codes = new Map(l.map(r => [r.code, r]));
}

/** Eintrag zu einem Wort der Zeile: „G01“ → G1, „G55“ → G54, „X12.5“ → X (null = unbekannt) */
export function refFor(letter: string, value: string): RefEntry | null {
  const L = letter.toUpperCase();
  if (L === "G" || L === "M") {
    const v = parseFloat(value);
    if (!Number.isFinite(v)) return null;
    let code = L + String(+v.toFixed(1));
    if (L === "G" && v >= 54 && v < 60) code = "G54";
    if (L === "G" && v > 38 && v < 39) code = "G38.2";
    return byCode().get(code) ?? null;
  }
  return byCode().get(L) ?? null;
}

export type TokenKind = "g0" | "g" | "m" | "axis" | "arc" | "feed" | "tool" | "word" | "comment" | "text";
export interface Token { text: string; kind: TokenKind; letter?: string; value?: string }

const KIND: Record<string, TokenKind> = { X: "axis", Y: "axis", Z: "axis", A: "axis", B: "axis", C: "axis", I: "arc", J: "arc", K: "arc", R: "arc", F: "feed", S: "feed", T: "tool" };

/** Zeile in Stücke zerlegen – aneinandergehängt ergeben sie wieder genau die Zeile */
export function tokenize(line: string): Token[] {
  const out: Token[] = [];
  if (line.startsWith("$") || line.startsWith("%")) return line ? [{ text: line, kind: "text" }] : [];
  const re = /\([^)]*(?:\)|$)|;.*$|([A-Za-z])(\s*)([-+]?(?:\d+\.?\d*|\.\d+))|[^A-Za-z(;]+|[A-Za-z]/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(line)) !== null) {
    const s = m[0];
    if (s[0] === "(" || s[0] === ";") out.push({ text: s, kind: "comment" });
    else if (m[1]) {
      const L = m[1].toUpperCase();
      const kind: TokenKind = L === "G" ? (parseFloat(m[3]) === 0 ? "g0" : "g") : L === "M" ? "m" : KIND[L] ?? "word";
      out.push({ text: s, kind, letter: L, value: m[3] });
    } else out.push({ text: s, kind: "text" });
  }
  return out;
}

const esc = (s: string) => s.replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));

/** Eingefärbte Zeile als HTML. G-Code ist fremder Text: jedes Stück läuft durch esc(). tip = Erklärung zum Eintrag */
export function lineHtml(line: string, tip: (r: RefEntry) => string): string {
  return tokenize(line).map(k => {
    if (k.kind === "text") return esc(k.text);
    const r = k.letter ? refFor(k.letter, k.value ?? "") : null;
    return `<i class="gc gc-${k.kind}"${r ? ` data-tip="${esc(tip(r))}"` : ""}>${esc(k.text)}</i>`;
  }).join("");
}
