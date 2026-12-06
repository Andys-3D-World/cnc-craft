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

const SAFE_Z = 5.0; // wie cam.ts

/** G-Code aus dem Plan */
/** Bahnen und Plan eines Fotos – in der App von Rust (photovcarve.rs, photo_check), sonst von photoVcarve.ts */
interface PhotoOut { plan: PhotoPlan; lines: string[]; cut: number; air: number; width: number }

/** G-Code des Fotos – der Rahmen um die Bahnen kommt aus Rust (gc_wrap), sonst wie bisher (photoGcodeTs) */
function photoGcode(r: PhotoOut, o: PhotoOpts, tool: MillingTool): string {
  const head = { key: "pvc.gcHead", vals: [["w", o.w], ["h", o.h], ["s", o.spacing]] as [string, number][] };
  return wrapProgram({
    texts: Object.fromEntries([head.key, ...WRAP_TEXTS].map(k => [k, ascii(tMm(k))])), head, name: ascii(String(tool.name)),
    d: tool.diameter, rpm: Math.round(tool.rpm || 12000), spindle: spindleCode("M3"), lines: r.lines
  }) ?? photoGcodeTs(r, o, tool);
}

export function photoGcodeTs(r: PhotoOut, o: PhotoOpts, tool: MillingTool): string {
  const c = (key: string, v?: Record<string, string | number>) => `(${ascii(tMm(key, v))})`;
  const rpm = Math.round(tool.rpm || 12000);
  return [
    c("pvc.gcHead", { w: o.w, h: o.h, s: o.spacing }),
    c("gc.tool", { name: tool.name, d: tool.diameter.toFixed(1) }),
    `G21 ${c("gc.unitMm")}`, `G90 ${c("gc.absolute")}`, "G17",
    `G0 Z${SAFE_Z.toFixed(2)} ${c("gc.safeZ")}`,
    `${spindleCode("M3")} S${rpm} ${c("gc.spindleOn", { rpm })}`,
    `G4 P3 ${c("gc.spinUp")}`,
    ...r.lines,
    `M5 ${c("gc.spindleOff")}`,
    `G0 X0 Y0 ${c("gc.park")}`,
    `M30 ${c("gc.end")}`
  ].join("\n") + "\n";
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
