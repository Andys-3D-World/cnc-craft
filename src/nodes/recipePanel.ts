/**
 * VORLAGEN im Knoten-Editor: mitgelieferte Abläufe, eigene Vorlagen (Name), als Datei weitergeben (*.cncgraph).
 * Das Fenster ist ein Rust-Teil (src-ui/recipew.rs); hier nur Laden, Speichern und die Datei-Fenster.
 */
import { open, save } from "@tauri-apps/plugin-dialog";
import { readFile, writeFile } from "@tauri-apps/plugin-fs";
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { Graph } from "./graph";
import { RECIPES } from "./recipes";
import { deleteRecipe, ownRecipes, parseRecipeFile, recipeFileText, saveRecipe } from "./graphStore";

const pathOf = (sel: any): string => (typeof sel === "object" && sel !== null ? sel.path : sel);

/** Ist das Vorlagen-Fenster offen? Dann schließt Esc nur das */
export function closeRecipePanel(): boolean {
  const el = document.querySelector(".ng-tpl");
  el?.remove();
  return !!el;
}

/**
 * box: Fenster des Editors, current: der Graph jetzt, load: Graph ersetzen (fragt vorher nach), log: Protokoll
 */
export function openRecipePanel(box: HTMLElement, current: () => Graph, load: (g: Graph, name: string) => void, log: (s: string) => void) {
  if (closeRecipePanel()) return;
  // das Fenster ist ein Rust-Teil (src-ui/recipew.rs); hier nur Laden, Speichern und die Datei-Fenster
  void loadRustUi().then(ui => ui!.recipe_open({
    t, box, log, builtins: RECIPES.map(r => ({ id: r.id, icon: r.icon })),
    own: () => ownRecipes().map(r => r.name),
    loadBuiltin: (id: string) => { const r = RECIPES.find(x => x.id === id); if (r) load(r.make(), t("ng.tpl." + r.id)); },
    loadOwn: (i: number) => { const r = ownRecipes()[i]; if (r) load(r.graph, r.name); },
    del: (name: string) => deleteRecipe(name),
    save: (name: string) => saveRecipe(name, current()),
    export: async (name: string) => {
      try {
        const sel = await save({ title: t("ng.tpl.export"), defaultPath: name + ".cncgraph", filters: [{ name: t("ng.tpl.fileType"), extensions: ["cncgraph"] }] });
        if (!sel) return;
        // genau den gewählten Pfad nehmen (nur der ist freigegeben)
        await writeFile(String(sel), new TextEncoder().encode(recipeFileText(name, current())));
        log(t("ng.tpl.exported", { p: String(sel) }));
      } catch (err) { log(t("ng.tpl.fileError", { e: String(err) })); }
    },
    import: async () => {
      try {
        const sel = await open({ multiple: false, directory: false, title: t("ng.tpl.import"), filters: [{ name: t("ng.tpl.fileType"), extensions: ["cncgraph"] }] });
        if (!sel) return;
        const r = parseRecipeFile(new TextDecoder().decode(await readFile(pathOf(sel))));
        if (!r) { log(t("ng.tpl.badFile")); return; }
        closeRecipePanel();
        load(r.graph, r.name || String(pathOf(sel)).split(/[\\/]/).pop() || "");
      } catch (err) { log(t("ng.tpl.fileError", { e: String(err) })); }
    }
  }));
}
