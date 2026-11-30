/**
 * PDF-LESER ohne Texte (Zwilling in Rust: src-tauri/src/importpdf.rs; Meldungen macht pdfImport.ts)
 * PDF- UND AI-IMPORT (Vektorgrafiken aus PDF, Adobe Illustrator ab CS mit PDF-Inhalt)
 *
 * Liest die Zeichenbefehle der Seiten: Linien, Bézierkurven, Rechtecke,
 * Transformationen (cm, q/Q). Text, Bilder und Schnittmasken werden übersprungen.
 * Mehrere Seiten landen übereinander.
 *
 * Das ist ein vereinfachter Leser: für die meisten Exporte aus Inkscape, Illustrator,
 * CorelDRAW, Affinity und CAD-Programmen reicht er. Wenn etwas fehlt: als SVG oder DXF exportieren.
 */
import type { ImpPath } from "./common.ts";
import { rustNowRaw } from "../wasm/rustNow.ts";

/** Was der PDF-Leser findet (ohne Texte). kind: "postscript"/"notpdf" = keine PDF-Datei */
export interface PdfParsed { kind: "pdf" | "postscript" | "notpdf"; paths: ImpPath[]; contents: number; textBlocks: number; skippedFilters: number }

/** PDF/AI lesen – nur in Rust (src-tauri/src/importpdf.rs, sofort als WebAssembly; Rohdaten hin) */
export async function pdfParse(bytes: Uint8Array): Promise<PdfParsed> {
  const r = rustNowRaw<{ ok?: PdfParsed }>("import_pdf_now", bytes);
  if (!r || typeof r !== "object" || !r.ok) throw new Error("import_pdf_now: Rust (WebAssembly) is not available");
  return r.ok;
}
