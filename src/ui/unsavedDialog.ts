/**
 * FRAGE-FENSTER mit mehreren Knöpfen (z. B. "Speichern?" beim Schließen, "Wiederherstellen?" nach Absturz)
 * Esc / Klick daneben = erster Knopf mit `cancel: true` (sonst der letzte).
 */
import { t } from "../i18n/i18n";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

interface Choice<K extends string> { key: K; label: string; primary?: boolean; cancel?: boolean }

/**
 * Die Entscheidung (welcher Knopf, Esc, Klick daneben) fällt immer hier. Mit dem Schalter „Rust“ zeichnet Rust nur das
 * Fenster (src-ui/choice.rs, mit eigenem Platz – es schließt kein anderes Rust-Fenster und wird von keinem geschlossen);
 * geht das nicht, kommt das bisherige Fenster.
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
    const show = (ui: any) => {
      let w: { remove(): void } | null = null;
      if (ui?.open_choice && options.rust2d) {
        try { w = choiceRust(ui, title, text, choices, danger, pick, () => done(fallback)); } catch (e) { console.warn("choice window (Rust):", e); }
      }
      win = w ?? choiceTs(title, text, choices, danger, pick, () => done(fallback));
      document.addEventListener("keydown", onKey, true);
    };
    if (options.rust2d) void loadRustUi().then(show, () => show(null)); else show(null);
  });
}

/** Rust-Fenster: Rust zeichnet Titel, Text und Knöpfe und meldet, welcher Knopf gedrückt wurde oder ob daneben geklickt wurde */
function choiceRust<K extends string>(ui: any, title: string, text: string, choices: Choice<K>[], danger: boolean, pick: (i: number) => void, outside: () => void) {
  // die Nummer sorgt dafür, dass ein altes Fenster beim Schließen kein neueres mitnimmt (wie ov.remove() im bisherigen Fenster)
  const id: number = ui.open_choice(JSON.stringify({ title, text, danger, buttons: choices.map(c => ({ label: c.label, primary: !!c.primary })) }), { pick, outside });
  return { remove: () => ui.close_choice(id) };
}

function choiceTs<K extends string>(title: string, text: string, choices: Choice<K>[], danger: boolean, pick: (i: number) => void, outside: () => void) {
  const ov = document.createElement("div");
  ov.id = "choice-dialog-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
      <div class="dlg-box" role="alertdialog" style="width:420px;">
        <h3></h3>
        <div class="dlg-hint"></div>
        <div class="dlg-buttons" style="justify-content:flex-end;"></div>
      </div>`;
  // Titel/Text können Dateinamen enthalten -> nur als Text
  ov.querySelector("h3")!.textContent = title;
  const hint = ov.querySelector<HTMLElement>(".dlg-hint")!;
  hint.textContent = text;
  hint.style.whiteSpace = "pre-line";
  if (danger) hint.style.color = "var(--color-danger)";
  const bar = ov.querySelector(".dlg-buttons")!;
  let focus: HTMLButtonElement | null = null;
  choices.forEach((c, i) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = c.primary ? "btn-primary" : "btn-secondary";
    b.textContent = c.label;
    b.addEventListener("click", () => pick(i));
    bar.appendChild(b);
    if (c.primary) focus = b;
  });
  ov.addEventListener("mousedown", e => { if (e.target === ov) outside(); });
  document.body.appendChild(ov);
  (focus as HTMLButtonElement | null)?.focus();
  return { remove: () => ov.remove() };
}

/** "Änderungen speichern?" – Speichern / Nicht speichern / Abbrechen */
export function askUnsaved(): Promise<"save" | "discard" | "cancel"> {
  return askChoice(t("unsaved.title"), t("unsaved.text"), [
    { key: "discard", label: t("unsaved.discard") },
    { key: "cancel", label: t("dlg.cancel"), cancel: true },
    { key: "save", label: t("unsaved.save"), primary: true }
  ]);
}
