/**
 * DIALOG „Foto mit dem V-Stichel“ (Fräse): Bild → parallele V-Nuten, deren Breite die Helligkeit nachbildet.
 * Gerechnet wird in photoVcarve.ts. Hier: Werte, Vorschau, G-Code als Auftrag laden oder speichern – gestartet wird nichts.
 */
import { wrapProgram, WRAP_TEXTS } from "../gcWrap";
import { isLathe } from "../machineMode";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, ascii, tMm } from "../i18n/i18n";
import { getTools, MillingTool, DEFAULT_PLUNGE } from "../toolLibrary";
import { spindleCode } from "../spindleDir";
import { loadGcodeFromText } from "../machineStream";
import { bedSizeMm } from "../editor/editorState";
import { loadImage, toGray } from "../importers/imageTrace";
import { resampleGray } from "../relief/imageRelief.ts";
import { withPost, postedText, postFileName, postExtensions } from "../post/postExport";
import { photoRun, PhotoOpts, PhotoPlan } from "../photoVcarve.ts";
import { dialogCalc } from "../dialogCalc";
import { fBtn, fCheck, fNum, fSel, openFrame } from "./formWindow";
import { smallStart } from "../rustSmallPaint";
import { loadRustUi } from "../rustUi";

/** Bahnen und Plan eines Fotos – in der App von Rust (photovcarve.rs, photo_check), sonst von photoVcarve.ts */
interface PhotoOut { plan: PhotoPlan; lines: string[]; cut: number; air: number; width: number }

/** G-Code des Fotos – der Rahmen um die Bahnen kommt aus Rust (gc_wrap) */
function photoGcode(r: PhotoOut, o: PhotoOpts, tool: MillingTool): string {
  const head = { key: "pvc.gcHead", vals: [["w", o.w], ["h", o.h], ["s", o.spacing]] as [string, number][] };
  return wrapProgram({
    texts: Object.fromEntries([head.key, ...WRAP_TEXTS].map(k => [k, ascii(tMm(k))])), head, name: ascii(String(tool.name)),
    d: tool.diameter, rpm: Math.round(tool.rpm || 12000), spindle: spindleCode("M3"), lines: r.lines
  });
}

/** Fenster öffnen – ein Rust-Teil (src-ui/photow.rs) */
export async function openPhotoVcarve(name: string, bytes: Uint8Array, log: (s: string) => void) {
  const ui = (await loadRustUi())!;
  // Rust hält Werte, Vorschau und Hinweise; Rechnen, Fenster-Rahmen, G-Code, Laden und Speichern bleiben hier
  const host = {
    t, isLathe, getTools, loadImage, toGray, bedSizeMm, resampleGray, photoRun, dialogCalc, openFrame, fNum, fSel, fCheck, fBtn, smallStart,
    DEFAULT_PLUNGE, photoGcode, loadGcodeFromText, postFileName, postExtensions, save,
    gcodeText: (r: PhotoOut, p: PhotoOpts, tool: MillingTool, lg: (s: string) => void) => postedText(withPost(() => photoGcode(r, p, tool)), lg),
    writeText: (p: string, text: string) => writeFile(p, new TextEncoder().encode(text)),
  };
  return ui.photo_vcarve_open(host, name, bytes, log);
}
