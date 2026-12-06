/**
 * LISTEN IN RUST ZEICHNEN (src-ui/jobw.rs u. a.). Die Fenster rechnen weiter selbst und geben hier nur fertige Zeilen
 * weiter. Das Rust-Modul ist beim Start schon geladen (main.ts); false = kein Element da oder Fehler im Rust-Teil.
 */
import { rustUiNow } from "../rustUi";

/** Eintrag einer Auswahl: Wert, Name, gesperrt – oder eine Gruppe */
export type SelOpt = { v: string; l: string; dis?: boolean } | { group: string; items: SelOpt[] };

/** im Rust-Teil zeichnen */
export function rustDraw(name: string, el: Element | null, data: unknown): boolean {
  if (!el) return false;
  try { rustUiNow()![name](el, JSON.stringify(data)); return true; } catch (e) { console.warn("Rust list", name, e); return false; }
}

/** Einträge einer Auswahl setzen; den Wert setzt danach das Fenster */
export function drawOptions(sel: HTMLSelectElement, list: SelOpt[]): void {
  rustDraw("mount_options", sel, list);
}
