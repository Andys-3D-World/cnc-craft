/**
 * QR-CODE EINFÜGEN (Extras → QR-Code)
 *
 * Der Code wird als geschlossene Umrisse eingefügt (Gruppe, shape.qrData merkt sich Text, Größe und
 * Fehlerkorrektur). Doppelklick auf den Code öffnet ihn wieder. Platzhalter wie {n} im Text werden
 * erst bei „Seriennummern“ (serial.ts) ersetzt.
 */
import { icon } from "../ui/icons";
import { app } from "./editorState";
import { createPolyline, groupBounds, newId, MM_TO_PIXEL } from "../shapeTransform";
import { t } from "../i18n/i18n";
import { rustNow } from "../wasm/rustNow";
import { dialogCalc, rustOnly } from "../dialogCalc";
import { loadRustUi, rustUiNow } from "../rustUi";

export type QrEcc = "L" | "M" | "Q" | "H";
export interface QrCode { version: number; size: number; modules: boolean[][] }
/** Strichcode: Striche in Modulen von links, ohne Ruhezone */
export interface Bars { width: number; bars: { x: number; w: number }[]; text: string }
export type CodeKind = "qr" | "code128" | "ean13";
/** size = Kantenlänge (QR) oder Breite (Strichcode) in mm, height nur Strichcode */
export interface QrData { text: string; size: number; ecc: QrEcc; kind: CodeKind; height: number }

/** fertiger Code: Striche (Code 128, EAN-13) oder QR-Code mit Umrissen; null = Text passt nicht */
type Code = Bars | (QrCode & { outlines: { x: number; y: number }[][] }) | null;

// Code und Formen rechnet Rust (src-ui/qrshapes.rs, Code aus barcode.rs / qrencode.rs)
function host() { return { createPolyline, newId, MM: MM_TO_PIXEL, rustNow }; }

/** Formen des QR-Codes, linke untere Ecke bei (x0, y0) in Welt-Pixeln. null = Text zu lang. */
export async function qrShapes(d: QrData, x0: number, y0: number, extra: Record<string, any> = {}): Promise<any[] | null> {
  const ui = rustUiNow();
  if (!ui) throw new Error("qr_parts: Rust (WebAssembly) is not available");
  return ui.qr_shapes_rs(host(), d, x0, y0, extra);
}

export function codeShapes(d: QrData, code: Code, x0: number, y0: number, extra: Record<string, any>): any[] | null {
  return rustUiNow()?.qr_code_shapes(host(), d, code, x0, y0, extra) ?? null;
}

/** Fenster öffnen – ein Rust-Teil (src-ui/qrw.rs); hier nur die Werkzeuge des Fensters. edit = Form eines vorhandenen Codes */
export function openQrDialog(log: (s: string) => void, done: () => void, edit?: any) {
  void loadRustUi().then(ui => ui!.qr_open({ t, log, done, app, icon, groupBounds, dialogCalc, rustOnly, codeShapes, mm: MM_TO_PIXEL }, edit));
}
