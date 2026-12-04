/**
 * LISTEN IM REITER „AUFTRAG“ IN RUST ZEICHNEN (Schalter „Rust“, src-ui/jobw.rs). Die Fenster rechnen weiter selbst und
 * geben hier nur fertige Zeilen weiter. false = Rust ist aus oder noch nicht geladen → das Fenster zeichnet wie bisher.
 */
import { options } from "../editor/editorState";
import { esc } from "../setupSheet";
import { loadRustUi, rustUiNow } from "../rustUi";

/** Eintrag einer Auswahl: Wert, Name, gesperrt – oder eine Gruppe */
export type SelOpt = { v: string; l: string; dis?: boolean } | { group: string; items: SelOpt[] };

/** im Rust-Teil zeichnen, wenn der Schalter an und das Modul schon geladen ist */
export function rustDraw(name: string, el: Element | null, data: unknown): boolean {
  if (!options.rust2d || !el) return false;
  const ui = rustUiNow();
  if (!ui) { void loadRustUi(); return false; }
  if (!ui[name]) return false;
  try { ui[name](el, JSON.stringify(data)); return true; } catch (e) { console.warn("Rust list", name, e); return false; }
}

/** Auswahl als HTML (bisheriger Weg) – Namen und Werte werden geschützt */
export function optsHtml(list: SelOpt[]): string {
  return list.map(o => "group" in o
    ? `<optgroup label="${esc(o.group)}">${optsHtml(o.items)}</optgroup>`
    : `<option value="${esc(o.v)}"${o.dis ? " disabled" : ""}>${esc(o.l)}</option>`).join("");
}

/** Einträge einer Auswahl setzen (Rust oder bisher); den Wert setzt danach das Fenster */
export function drawOptions(sel: HTMLSelectElement, list: SelOpt[]): void {
  if (!rustDraw("mount_options", sel, list)) sel.innerHTML = optsHtml(list);
}
