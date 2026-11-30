/**
 * DXF-IMPORT: Texte (Einheit, Hinweise, Info) zum Ergebnis des Lesers. In der App liest Rust (src-tauri/src/importdxf.rs),
 * sonst dieselbe Rust-Datei als WebAssembly (dxfParse.ts) – importRust.ts, readInRust.
 */
import { ImportResult, emptyResult } from "./common";
import { dxfParse, UNITS_TO_MM, type DxfParsed } from "./dxfParse";
import { readInRust } from "./importRust";
import { t } from "../i18n/i18n";

export async function parseDxf(text: string): Promise<ImportResult> {
  const p = await readInRust<DxfParsed>("import_dxf", { text }, () => dxfParse(text));
  if (p.binary) throw new Error(t("dxf.errBinary"));
  const res: ImportResult = { ...emptyResult(), paths: p.paths, circles: p.circles, texts: p.texts };
  const unitKey = (UNITS_TO_MM[p.units] || [1, "dxf.unit.none"])[1];
  const unitName = unitKey.startsWith("dxf.") ? t(unitKey) : unitKey;
  const skipped = new Set(p.skipped.map(([k]) => k));
  const skippedList = p.skipped.map(([k, v]) => `${v}× ${k}`).join(", ");
  if (skippedList) res.warnings.push(t("dxf.skipped", { list: skippedList }));
  if (p.units === 0) res.warnings.push(t("dxf.noUnits"));
  res.info = `DXF (${unitName}): ` + p.counts.filter(([k]) => !skipped.has(k)).map(([k, v]) => `${v}× ${k}`).join(", ");
  return res;
}
