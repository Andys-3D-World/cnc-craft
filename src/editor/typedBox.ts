/**
 * EINGABEFELDER AN DER MAUS (getippte Maße beim Zeichnen) – die Rechnung steht in typedValues.ts
 *
 * Öffnet sich, sobald man beim Zeichnen eine Zahl tippt (tools.ts → onToolKey). Tab = nächstes Feld,
 * Enter = Punkt/Form setzen, Esc = Felder schließen (die Zeichnung läuft weiter). Ein Klick auf die
 * Zeichenfläche setzt ebenfalls – mit den getippten Werten.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { rustUiNow } from "../rustUi";
import { isInch, unitName } from "../units";
import { fieldsFor, Lock } from "./typedValues";

export interface TypedHooks {
  change: () => void;   // Werte geändert: Vorschau neu
  commit: () => void;   // Enter
  empty: () => void;    // Enter ohne Werte (z. B. Linie fertig)
}

let mouse = { x: 0, y: 0 };
/** Die Felder baut src-ui/typedw.rs (Rechnung aus inputs.rs); gesetzt, solange sie offen sind */
let rui: any = null;

// Maus-Position auf dem Bildschirm merken (gilt auch in der 3D-Ansicht, die die Maus umrechnet)
if (typeof window !== "undefined") {
  window.addEventListener("mousemove", e => {
    mouse = { x: e.clientX, y: e.clientY };
  }, true);
}

export function typedOpen(): boolean { return rui ? !!rui.typed_is_open() : false; }

/** Die getippten Werte: Längen in Zeichen-Einheiten (Welt-Pixel), Winkel in Grad */
export function typedLock(): Lock {
  return rui ? rui.typed_lock() as Lock : {};
}

/** Felder öffnen; first = erstes getipptes Zeichen (kommt ins Feld focus). false = Werkzeug kennt keine Felder */
export function openTypedBox(tool: string, first: string, hooks: TypedHooks, focus = 0): boolean {
  if (!fieldsFor(tool)) return false;
  closeTypedBox();
  rui = rustUiNow();
  const texts = Object.fromEntries(keysWithPrefix("typed.").map(k => [k, t(k)]));
  return rui.typed_open(tool, first, focus, mouse.x, mouse.y, unitName(), JSON.stringify(texts), { ...hooks, inch: () => isInch() });
}

export function closeTypedBox() {
  rui?.typed_close();
  rui = null;
}
