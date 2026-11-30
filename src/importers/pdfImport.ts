/**
 * PDF- UND AI-IMPORT: Meldungen zum Ergebnis des Lesers. In der App liest Rust (src-tauri/src/importpdf.rs), sonst
 * dieselbe Rust-Datei als WebAssembly (pdfParse.ts) – importRust.ts, readInRust.
 */
import { ImportResult, emptyResult } from "./common";
import { pdfParse } from "./pdfParse";
import { readInRust } from "./importRust";
import { t } from "../i18n/i18n";

export async function parsePdf(bytes: Uint8Array): Promise<ImportResult> {
  const p = await readInRust<Awaited<ReturnType<typeof pdfParse>>>("import_pdf", bytes, () => pdfParse(bytes));
  if (p.kind === "postscript") throw new Error(t("pdf.errPostscript"));
  if (p.kind === "notpdf") throw new Error(t("pdf.errNotPdf"));
  if (!p.contents) throw new Error(t("pdf.errNoVectors"));
  const res: ImportResult = { ...emptyResult(), paths: p.paths };
  if (p.textBlocks) res.warnings.push(t("pdf.textSkipped"));
  if (p.skippedFilters) res.warnings.push(t("pdf.filterSkipped", { n: p.skippedFilters }));
  if (p.contents > 1) res.warnings.push(t("pdf.multiple", { n: p.contents }));
  res.info = t("pdf.info", { n: res.paths.length });
  return res;
}
