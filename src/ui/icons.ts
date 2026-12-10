/**
 * EIGENE SYMBOLE (SVG) – sehen auf Windows, Mac und Linux gleich aus.
 * Alle Symbole: 24×24, Linienstärke über CSS (currentColor). Die Tabelle steht in Rust (src-wasm/icons.rs) und wird beim
 * ersten Zugriff einmal geholt (nicht beim Laden der Datei: dann ist das WebAssembly noch nicht da).
 */
import { rustNow } from "../wasm/rustNow.ts";

let table: Record<string, string> | null = null;
/** Tabelle aus Rust; null = WebAssembly noch nicht geladen (dann wird nichts gemerkt und beim nächsten Mal neu gefragt) */
function icons(): Record<string, string> | null {
  return table ??= rustNow<Record<string, string>>("table", { name: "icons" });
}

export function icon(name: string, size = 18): string {
  const p = icons();
  // ohne Tabelle (nur ganz am Start) ein leeres Symbol – nie ein falsches
  const body = p ? p[name] || p.select : "";
  return `<svg class="ico" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;
}

export const hasIcon = (name: string) => { const p = icons(); return !!p && Object.prototype.hasOwnProperty.call(p, name); };
