/**
 * Post-processor choice (router only): rows under "Save G-code". Only the saved file is affected –
 * the notes next to the choice say what has not run on a real machine.
 */
import { t } from "../i18n/i18n";
import { postById, POSTS } from "../post/posts";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";
import { postSetting, loadPostSetting, savePostSetting } from "../post/postSetting";
import { panelHtml } from "./panelTpl";


// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function postRowsHtml(): string {
  return panelHtml("postRows", t);
}

export function initPostPanel(root: HTMLElement) {
  loadPostSetting();
  // Schalter „Rust“: die Zeilen verdrahtet src-ui/postw.rs (gleiches Verhalten); ohne Rust-Teil wie bisher
  if (options.rust2d) {
    const host = { posts: POSTS, setting: postSetting, t: (k: string, v?: Record<string, string>) => t(k, v) };
    void loadRustUi().then(ui => ui?.post_panel_init ? ui.post_panel_init(root, host) : initPostPanelTs(root));
    return;
  }
  initPostPanelTs(root);
}

function initPostPanelTs(root: HTMLElement) {
  const id = root.querySelector<HTMLSelectElement>("#post-id"), unit = root.querySelector<HTMLSelectElement>("#post-unit");
  const tools = root.querySelector<HTMLSelectElement>("#post-tools"), toolsRow = root.querySelector<HTMLElement>("#post-tools-row");
  const note = root.querySelector<HTMLElement>("#post-note");
  if (!id || !unit || !tools || !toolsRow || !note) return;
  const show = () => {
    const def = postById(postSetting.id);
    id.value = def.id;
    unit.value = postSetting.inch ? "inch" : "mm";
    tools.value = postSetting.toolTable ? "table" : "pause";
    toolsRow.style.display = def.hasToolTable ? "" : "none";
    const lines: string[] = [];
    if (!def.rewrite && !postSetting.inch) lines.push(t("post.note.grbl"));
    else {
      lines.push(t("post.note.fileOnly", { ext: def.ext }));
      for (const k of def.notes) lines.push(t(k, { name: def.name }));
      if (!def.rewrite) lines.push(t("post.note.grblInch"));
      if (def.hasToolTable) lines.push(t(postSetting.toolTable ? "post.note.table" : "post.note.pause"));
    }
    note.replaceChildren(...lines.map(l => { const d = document.createElement("div"); d.textContent = l; return d; }));
    note.classList.toggle("warn", def.rewrite || postSetting.inch);
  };
  id.addEventListener("change", () => { postSetting.id = postById(id.value).id; savePostSetting(); show(); });
  unit.addEventListener("change", () => { postSetting.inch = unit.value === "inch"; savePostSetting(); show(); });
  tools.addEventListener("change", () => { postSetting.toolTable = tools.value === "table"; savePostSetting(); show(); });
  window.addEventListener("cnc-language-changed", show);
  show();
}
