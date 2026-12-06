/**
 * ZEICHEN-OBERFLÄCHE (wie LightBurn):
 *   - renderCamPanel():      schmale Leiste links mit den Zeichenwerkzeugen
 *   - renderEditorToolbar(): Werkzeugleiste über der Zeichenfläche
 *                            (Datei, Bearbeiten, Drehen/Spiegeln, Ausrichten, Fang-Optionen)
 * Seltener gebrauchte, zusammengehörige Knöpfe stecken in aufklappenden Gruppen (ui/flyout.ts).
 *
 * Knöpfe mit data-tool="..." wählen ein Werkzeug (siehe toolsHandler.ts),
 * Knöpfe mit data-cmd="..." führen einen Befehl aus (siehe editor/commands.ts).
 */
import { t } from "../i18n/i18n";
import { materialOptionsHtml } from "../materialView";
import { flyCur } from "./flyout";
import { panelHtml } from "./panelTpl";
import { FLY_TOOLS } from "./toolbarTpl";
import { loadRustUi } from "../rustUi";

/** Linke Werkzeugleiste */
export function renderCamPanel(container: HTMLElement) {
  // HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in toolbarTpl.ts; die Gruppen-Knöpfe zeigen das zuletzt benutzte Werkzeug
  const s: Record<string, string> = {};
  for (const [g, items] of Object.entries(FLY_TOOLS)) s["fly." + g] = panelHtml(`flyBtn.${g}.${flyCur(g, items)}`, t);
  container.innerHTML = panelHtml("leftBar", t, s);
  // die Abkürzungen verdrahtet src-ui/panelsw.rs
  void loadRustUi().then(ui => ui!.left_bar_wire(container));
}

/** Werkzeugleiste über der Zeichenfläche */
export function renderEditorToolbar(container: HTMLElement) {
  // HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in toolbarTpl.ts; die Material-Liste baut materialView.ts
  container.innerHTML = panelHtml("editorBar", t, { matOpts: materialOptionsHtml(t) });
  // das Ein-/Ausblenden verdrahtet src-ui/panelsw.rs
  void loadRustUi().then(ui => ui!.editor_bar_wire(container));
}
