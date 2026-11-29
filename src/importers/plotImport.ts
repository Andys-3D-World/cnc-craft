/**
 * HPGL/PLT-IMPORT (Schneideplotter, CorelDRAW-, Inkscape-, SignCut-Export)
 * und G-CODE-IMPORT (vorhandene .nc/.gcode-Dateien als Konturen anzeigen/weiterbearbeiten).
 */
import { ImportResult, emptyResult } from "./common";
import { hpglParse, gcodeParse } from "./plotParse";
import { readInRust } from "./importRust";
import { t } from "../i18n/i18n";

// In der App liest Rust (src-tauri/src/importplt.rs), sonst plotParse.ts – beide lesen gleich (importRust.ts, readInRust)
type Plot = ReturnType<typeof hpglParse>;

export async function parseHpgl(text: string): Promise<ImportResult> {
  const p = await readInRust<Plot>("import_plt", { kind: "hpgl", text }, () => hpglParse(text));
  const res = { ...emptyResult(), paths: p.paths, circles: p.circles };
  res.info = t("hpgl.info", { paths: res.paths.length, circles: res.circles.length, n: p.n });
  return res;
}

export async function parseGcode(text: string): Promise<ImportResult> {
  const p = await readInRust<ReturnType<typeof gcodeParse>>("import_plt", { kind: "gcode", text }, () => gcodeParse(text));
  const res = { ...emptyResult(), paths: p.paths, circles: p.circles };
  res.info = t("gcodeImp.info", { n: res.paths.length, lines: p.n });
  if (res.paths.length) res.warnings.push(t("gcodeImp.warn"));
  return res;
}
