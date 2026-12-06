/**
 * FRAGE-FENSTER mit mehreren Knöpfen (z. B. "Speichern?" beim Schließen, "Wiederherstellen?" nach Absturz)
 * Esc / Klick daneben = erster Knopf mit `cancel: true` (sonst der letzte).
 */
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";

interface Choice<K extends string> { key: K; label: string; primary?: boolean; cancel?: boolean }

/**
 * Die Entscheidung (welcher Knopf, Esc, Klick daneben) fällt immer hier. Das Fenster zeichnet Rust (src-ui/choice.rs,
 * mit eigenem Platz – es schließt kein anderes Rust-Fenster und wird von keinem geschlossen). Geht das Zeichnen schief,
 * gilt der Abbrechen-Knopf (die Frage bleibt nie hängen).
 */
export function askChoice<K extends string>(title: string, text: string, choices: Choice<K>[], danger = false): Promise<K> {
  return new Promise(resolve => {
    document.getElementById("choice-dialog-overlay")?.remove();
    const fallback = (choices.find(c => c.cancel) || choices[choices.length - 1]).key;
    let win: { remove(): void } | null = null;
    const done = (k: K) => { win?.remove(); document.removeEventListener("keydown", onKey, true); resolve(k); };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); done(fallback); }
    };
    const pick = (i: number) => { const c = choices[i]; if (c) done(c.key); };
    void loadRustUi().then(ui => {
      win = choiceRust(ui, title, text, choices, danger, pick, () => done(fallback));
      document.addEventListener("keydown", onKey, true);
    }).catch(e => { console.warn("choice window (Rust):", e); done(fallback); });
  });
}

/** Rust-Fenster: Rust zeichnet Titel, Text und Knöpfe und meldet, welcher Knopf gedrückt wurde oder ob daneben geklickt wurde */
function choiceRust<K extends string>(ui: any, title: string, text: string, choices: Choice<K>[], danger: boolean, pick: (i: number) => void, outside: () => void) {
  // die Nummer sorgt dafür, dass ein altes Fenster beim Schließen kein neueres mitnimmt
  const id: number = ui.open_choice(JSON.stringify({ title, text, danger, buttons: choices.map(c => ({ label: c.label, primary: !!c.primary })) }), { pick, outside });
  return { remove: () => ui.close_choice(id) };
}

/** "Änderungen speichern?" – Speichern / Nicht speichern / Abbrechen */
export function askUnsaved(): Promise<"save" | "discard" | "cancel"> {
  return askChoice(t("unsaved.title"), t("unsaved.text"), [
    { key: "discard", label: t("unsaved.discard") },
    { key: "cancel", label: t("dlg.cancel"), cancel: true },
    { key: "save", label: t("unsaved.save"), primary: true }
  ]);
}
