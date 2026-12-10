/**
 * POST-PROCESSORS (types and lookup)
 *
 * The controllers themselves (values, templates, where the values come from, which manuals) are a table in Rust:
 * src-wasm/posts.rs. The program is turned into a file for the controller by src-tauri/src/postproc.rs.
 */
import { rustOnly } from "../wasm/rustNow.ts";

export interface PostDef {
  /** stored in the setting – do not change once released */
  id: string;
  /** shown in the list (a product name, not translated) */
  name: string;
  /** ending of the saved file, without the dot */
  ext: string;
  /** false: the program stays as CNC Craft writes it for GRBL (only inches are converted) */
  rewrite: boolean;
  /** lines written first */
  start: string[];
  /** lines written instead of the program end (M30); null keeps the line */
  end: string[] | null;
  /** tool change when the controller knows the tool lengths; null keeps the line as it is */
  toolTable: string[] | null;
  /** tool change as a plain pause (no tool table) */
  toolPause: string[] | null;
  /** G4 P: "s" seconds as written, "s." seconds always with a decimal point, "ms" milliseconds */
  dwell: "s" | "s." | "ms";
  /** seconds to wait after the spindle starts where the program has no wait of its own (0 = add nothing) */
  spinUp: number;
  /** 0 = no line numbers, otherwise the step (10 gives N10, N20 …) */
  lineNumbers: number;
  /** "paren" = (comment), "semicolon" = ; comment */
  comment: "paren" | "semicolon";
  /** path tolerance for {blend}, in mm */
  blend: number;
  /** tool lengths from the tool table can be chosen (T… M6 and G43 H…) */
  hasToolTable: boolean;
  /** texts shown next to the choice (keys in src/i18n/lang) */
  notes: string[];
  /** comment lines for the top of the file (keys in src/i18n/lang) */
  fileNotes: string[];
}

let list: PostDef[] | null = null;
/** All controllers (table in Rust, fetched once; not at import time – the WebAssembly is not loaded then) */
export const posts = (): PostDef[] => list ??= rustOnly<PostDef[]>("table", { name: "posts" }, "posts");

/** Same as DEFAULT_POST in src-wasm/posts.rs (a plain word, so it may be used at import time) */
export const DEFAULT_POST = "grbl";

export function postById(id: string | null | undefined): PostDef {
  const all = posts();
  return all.find(p => p.id === id) ?? all[0];
}
