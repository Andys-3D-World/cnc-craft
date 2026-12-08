/**
 * FRAGE-FENSTER mit mehreren Knöpfen (z. B. "Speichern?" beim Schließen, "Wiederherstellen?" nach Absturz)
 * Esc / Klick daneben = erster Knopf mit `cancel: true` (sonst der letzte).
 */
import { t } from "../i18n/i18n";
import { loadRustUi, rustUiNow } from "../rustUi";

interface Choice<K extends string> { key: K; label: string; primary?: boolean; cancel?: boolean }

/**
 * Die Entscheidung (welcher Knopf, Esc, Klick daneben) fällt in src-ui/choiceh.rs, das Fenster zeichnet src-ui/choice.rs
 * (mit eigenem Platz – es schließt kein anderes Rust-Fenster und wird von keinem geschlossen). Geht etwas schief, gilt der
 * Abbrechen-Knopf (die Frage bleibt nie hängen).
 */
export function askChoice<K extends string>(title: string, text: string, choices: Choice<K>[], danger = false): Promise<K> {
  const now = rustUiNow();
  if (now) return now.ask_choice(title, text, choices, danger);
  const fallback = (choices.find(c => c.cancel) || choices[choices.length - 1]).key;
  return loadRustUi().then(ui => ui!.ask_choice(title, text, choices, danger) as Promise<K>)
    .catch(e => { console.warn("choice window (Rust):", e); return fallback; });
}

/** "Änderungen speichern?" – Speichern / Nicht speichern / Abbrechen */
export function askUnsaved(): Promise<"save" | "discard" | "cancel"> {
  return askChoice(t("unsaved.title"), t("unsaved.text"), [
    { key: "discard", label: t("unsaved.discard") },
    { key: "cancel", label: t("dlg.cancel"), cancel: true },
    { key: "save", label: t("unsaved.save"), primary: true }
  ]);
}
