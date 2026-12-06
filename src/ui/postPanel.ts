/**
 * Post-processor choice (router only): rows under "Save G-code". Only the saved file is affected –
 * the notes next to the choice say what has not run on a real machine. The rows are wired in src-ui/postw.rs.
 */
import { t } from "../i18n/i18n";
import { POSTS } from "../post/posts";
import { loadRustUi } from "../rustUi";
import { postSetting, loadPostSetting } from "../post/postSetting";
import { panelHtml } from "./panelTpl";


// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function postRowsHtml(): string {
  return panelHtml("postRows", t);
}

export function initPostPanel(root: HTMLElement) {
  loadPostSetting();
  // die Zeilen verdrahtet src-ui/postw.rs
  const host = { posts: POSTS, setting: postSetting, t: (k: string, v?: Record<string, string>) => t(k, v) };
  void loadRustUi().then(ui => ui!.post_panel_init(root, host));
}
