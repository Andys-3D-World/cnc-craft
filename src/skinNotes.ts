/**
 * ONION SKIN – what a finished program says about it (the notes cam.ts writes, see onionSkin.ts).
 * Used by the simulation (material thickness, so the skin shows as material that is left) and the setup sheet.
 * Works in every built-in language and for a program that was saved and loaded again.
 * Read only in Rust (src-tauri/src/onionskin.rs, as WebAssembly); only the comment lines go there.
 */
import { allBuiltinTexts, ascii, tMm } from "./i18n/i18n";
import { rustNow } from "./wasm/rustNow";
import type { SkinInfo } from "./onionSkin";

const infoOk = (r: any) => r === null || (!!r && [r.stock, r.hMin, r.hMax].every(Number.isFinite) && Number.isInteger(r.shapes) && r.shapes > 0 && Number.isInteger(r.cut));

/** null = the program has no onion skin (or Rust did not answer – then nothing is shown as a skin) */
export function skinInfo(lines: ArrayLike<string>): SkinInfo | null {
  const texts = (key: string) => [...allBuiltinTexts(key), tMm(key)].map(ascii);
  const comments: string[] = [];
  for (let i = 0; i < lines.length; i++) { const l = lines[i]; if (l && l.charCodeAt(0) === 40) comments.push(l); }   // "("
  if (!comments.length) return null;
  const r = rustNow<unknown[]>("skin_check", { calls: [["gcode", comments, texts("gc.skin"), texts("gc.skinCut")]] })?.[0];
  if (r === undefined || !infoOk(r)) { console.warn("onion skin notes: no usable answer from Rust (WebAssembly)"); return null; }
  return r as SkinInfo | null;
}
