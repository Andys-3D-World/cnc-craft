/**
 * SERIENNUMMERN UND VARIABLER TEXT (Extras → Seriennummern / CSV)
 *
 * Die Auswahl ist die Vorlage. Texte (textData) und QR-Codes (qrData) dürfen Platzhalter enthalten ({n}, {Spalte} …).
 * Das Fenster baut src-ui/serialw.rs, die Kopien baut src-ui/serialrun.rs (WebAssembly). Hier bleiben nur
 * Datei-Dialog und Datei lesen (Tauri-Plugins) und was Rust braucht.
 */
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { app } from "./editorState";
import { cloneShape, groupBounds, newId, translateShape, MM_TO_PIXEL } from "../shapeTransform";
import { selectedShapes } from "./selection";
import { traceTextWithFont, textShapes } from "./textTool";
import { qrShapes } from "./qrTool";
import { t, keysWithPrefix } from "../i18n/i18n";
import { rustUiNow } from "../rustUi";
import { fillIn, varsFor } from "./serialText";

async function pickCsv(): Promise<string | null> {
  const pick = await open({ multiple: false, directory: false, title: t("ser.csvLoad"), filters: [{ name: "CSV", extensions: ["csv", "txt", "tsv"] }] });
  if (!pick) return null;
  return typeof pick === "object" && pick !== null ? (pick as any).path : pick; // Pfad unverändert lesen
}
async function read(path: string): Promise<string> { return new TextDecoder("utf-8").decode(await readFile(path)); }

function host() {
  return {
    app, cloneShape, groupBounds, newId, translateShape, MM_TO_PIXEL, selectedShapes, traceTextWithFont, textShapes, qrShapes, t,
    keysWithPrefix, fillIn, varsFor, pickCsv, read
  };
}

export function openSerialDialog(log: (s: string) => void, done: () => void) { rustUiNow()?.ser_open(host(), log, done); }
