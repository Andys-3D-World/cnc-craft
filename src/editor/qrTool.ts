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
import type { QrEcc, QrCode } from "./qrcode";
import type { Bars } from "./barcode";
import { t } from "../i18n/i18n";
import { rustNow } from "../wasm/rustNow";
import { dialogCalc, rustOnly } from "../dialogCalc";
import { loadRustUi } from "../rustUi";

export type CodeKind = "qr" | "code128" | "ean13";
/** size = Kantenlänge (QR) oder Breite (Strichcode) in mm, height nur Strichcode */
export interface QrData { text: string; size: number; ecc: QrEcc; kind: CodeKind; height: number }

const DEF: QrData = { text: "https://github.com/Andys-3D-World/cnc-craft", size: 30, ecc: "M", kind: "qr", height: 15 };

/** fertiger Code: Striche (Code 128, EAN-13) oder QR-Code mit Umrissen; null = Text passt nicht */
type Code = Bars | (QrCode & { outlines: { x: number; y: number }[][] }) | null;
const isBars = (d: QrData) => d.kind === "code128" || d.kind === "ean13";

/** Den Code rechnet nur Rust (barcode.rs, qrencode.rs) in der WebAssembly-Datei – schnell genug fürs Fenster.
 * Die Antwort ist verpackt ({ code }), damit „Text passt nicht“ (null) keine fehlende Antwort ist */
const codeCmd = (d: QrData) => (isBars(d) ? "barcode_parts" : "qr_parts");
const codeArgs = (d: QrData) => (isBars(d) ? { op: "bars", kind: d.kind, text: d.text } : { op: "encode", text: d.text, ecc: d.ecc });
const hasCode = (r: { code: Code } | null) => !!r && typeof r === "object" && "code" in r;
function codeOf(d: QrData): Code {
  const r = rustNow<{ code: Code }>(codeCmd(d), codeArgs(d));
  if (!hasCode(r)) throw new Error(`${codeCmd(d)}: Rust (WebAssembly) is not available`);
  return r!.code;
}

/** Formen des QR-Codes, linke untere Ecke bei (x0, y0) in Welt-Pixeln. null = Text zu lang. In der App rechnet Rust den Code. */
export async function qrShapes(d: QrData, x0: number, y0: number, extra: Record<string, any> = {}): Promise<any[] | null> {
  return codeShapes(d, codeOf(d), x0, y0, extra);
}

export function codeShapes(d: QrData, code: Code, x0: number, y0: number, extra: Record<string, any>): any[] | null {
  const groupId = extra.groupId || "qr-" + newId();
  if (isBars(d)) {
    const b = code as Bars | null;
    if (!b) return null;
    const m = (d.size / b.width) * MM_TO_PIXEL, h = Math.max(1, d.height || DEF.height) * MM_TO_PIXEL;
    return b.bars.map(k => createPolyline(
      [[k.x, 0], [k.x + k.w, 0], [k.x + k.w, 1], [k.x, 1]].map(([x, y]) => ({ x: x0 + x * m, y: y0 + y * h })), true, "on-line",
      { ...extra, groupId, qrData: { ...d }, source: "Barcode" }
    ));
  }
  const qr = code as Exclude<Code, Bars>;
  const loops = qr ? qr.outlines : null;
  if (!qr || !loops) return null;
  const mod = (d.size / qr.size) * MM_TO_PIXEL;
  return loops.map(loop => createPolyline(
    loop.map(q => ({ x: x0 + q.x * mod, y: y0 + (qr.size - q.y) * mod })), true, "on-line",
    { ...extra, groupId, qrData: { ...d }, source: "QR" }
  ));
}

/** Fenster öffnen – ein Rust-Teil (src-ui/qrw.rs); hier nur die Werkzeuge des Fensters. edit = Form eines vorhandenen Codes */
export function openQrDialog(log: (s: string) => void, done: () => void, edit?: any) {
  void loadRustUi().then(ui => ui!.qr_open({ t, log, done, app, icon, groupBounds, dialogCalc, rustOnly, codeShapes, mm: MM_TO_PIXEL }, edit));
}
