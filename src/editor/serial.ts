/**
 * SERIENNUMMERN UND VARIABLER TEXT (Extras → Seriennummern / CSV)
 *
 * Die Auswahl ist die Vorlage. Texte (textData) und QR-Codes (qrData) dürfen Platzhalter enthalten:
 *   {n}            fortlaufende Nummer (Start, Schritt, Stellen mit führenden Nullen)
 *   {Spaltenname}  Wert aus einer CSV-Datei (erste Zeile = Spaltennamen), {1}, {2} … = Spalte 1, 2 …
 * Daraus entstehen Kopien im Raster (nach rechts, dann nach oben); jede Kopie bekommt ihre eigenen Werte. Die Vorlage wird zur 1. Kopie.
 * Andere Formen der Auswahl (Rahmen, Löcher …) werden einfach mitkopiert.
 */
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { app } from "./editorState";
import { cloneShape, groupBounds, newId, translateShape, MM_TO_PIXEL } from "../shapeTransform";
import { selectedShapes } from "./selection";
import { traceTextWithFont, textShapes, TextParams } from "./textTool";
import { qrShapes, QrData } from "./qrTool";
import { t, keysWithPrefix } from "../i18n/i18n";
import { rustUiNow } from "../rustUi";
import { fillIn, varsFor, type Csv } from "./serialText";

const KEEP = ["laserLayerId", "toolId", "plasmaCutId", "millingDepth"];

interface SerialOptions { start: number; step: number; digits: number; count: number; cols: number; gap: number; }

/** Vorlage zerlegen: Texte und QR-Codes (je Gruppe + Inhalt) und übrige Formen */
function units(sel: any[]) {
  const texts = new Map<string, any[]>(), qrs = new Map<string, any[]>(), others: any[] = [];
  for (const s of sel) {
    if (s.textData) { const k = (s.groupId || s.id) + JSON.stringify(s.textData); if (!texts.has(k)) texts.set(k, []); texts.get(k)!.push(s); }
    else if (s.qrData) { const k = (s.groupId || s.id) + JSON.stringify(s.qrData); if (!qrs.has(k)) qrs.set(k, []); qrs.get(k)!.push(s); }
    else others.push(s);
  }
  return { texts: [...texts.values()], qrs: [...qrs.values()], others };
}

function keepProps(s: any): Record<string, any> {
  const r: Record<string, any> = {};
  for (const k of KEEP) if (s[k] !== undefined) r[k] = s[k];
  return r;
}

async function makeCopies(sel: any[], o: SerialOptions, csv: Csv | null, n: number): Promise<any[]> {
  const u = units(sel);
  // erst alle Kopien an der Stelle der Vorlage bauen, dann nach der größten Kopie im Raster verteilen
  // (Werte aus der CSV können länger sein als die Platzhalter)
  const copies: any[][] = [];
  for (let i = 0; i < n; i++) {
    const vars = varsFor(i, o, csv);
    const gids = new Map<string, string>();
    const gid = (old: string | undefined) => {
      if (!old) return undefined;
      if (!gids.has(old)) gids.set(old, old.split("-")[0] + "-" + newId());
      return gids.get(old);
    };
    const made: any[] = [];
    for (const m of u.texts) {
      const tb = groupBounds(m)!;
      const p: TextParams = { ...m[0].textData, text: fillIn(m[0].textData.text, vars) };
      const res = await traceTextWithFont(p);
      if (!res.traced.loops.length) continue;
      made.push(...textShapes(p, res.traced, tb.minX, tb.minY, m[0].millingMode, { ...keepProps(m[0]), groupId: gid(m[0].groupId) }));
    }
    for (const m of u.qrs) {
      const qb = groupBounds(m)!;
      const d: QrData = { ...m[0].qrData, text: fillIn(m[0].qrData.text, vars) };
      const shapes = await qrShapes(d, qb.minX, qb.minY, { ...keepProps(m[0]), groupId: gid(m[0].groupId) });
      if (!shapes) throw new Error(t("qr.tooLong"));
      made.push(...shapes);
    }
    for (const s of u.others) {
      const c = cloneShape(s);
      c.id = newId();
      delete c.gen; // Kopie ist kein Generator-Lauf mehr
      if (c.groupId) c.groupId = gid(c.groupId);
      made.push(c);
    }
    copies.push(made);
  }
  let w = 0, h = 0;
  for (const c of copies) {
    const b = groupBounds(c);
    if (b) { w = Math.max(w, b.maxX - b.minX); h = Math.max(h, b.maxY - b.minY); }
  }
  const cw = w + o.gap * MM_TO_PIXEL, ch = h + o.gap * MM_TO_PIXEL;
  copies.forEach((c, i) => {
    const dx = (i % o.cols) * cw, dy = Math.floor(i / o.cols) * ch; // nach rechts, dann nach oben (Nullpunkt liegt unten links)
    if (dx || dy) c.forEach(s => translateShape(s, dx, dy));
  });
  return copies.flat();
}

/** Kopien bauen und die Vorlage ersetzen */
async function applyCopies(sel: any[], m: SerialOptions, csv: Csv | null, n: number, log: (s: string) => void, done: () => void) {
  try {
    const made = await makeCopies(sel, m, csv, n);
    const st = app();
    const ids = new Set(sel.map(s => s.id));
    st.shapes = [...st.shapes.filter((s: any) => !ids.has(s.id)), ...made];
    st.selectedShapeIds = made.map(s => s.id);
    log(t("ser.done", { n }));
  } catch (e) {
    log(t("ser.error", { e: String((e as Error)?.message || e) }));
  }
  done();
}

export function openSerialDialog(log: (s: string) => void, done: () => void) {
  const sel = selectedShapes();
  // das Fenster baut src-ui/serialw.rs (Platzhalter, CSV, Vorschau, Werte merken); hier bleiben
  // Datei-Dialog, Datei lesen und das Bauen der Kopien
  const texts = sel.map(s => s.textData?.text ?? s.qrData?.text).filter((x): x is string => typeof x === "string");
  const tx = Object.fromEntries([...keysWithPrefix("ser."), "dlg.cancel"].map(k => [k, t(k)]));
  rustUiNow()!.serial_open(texts, sel.length, JSON.stringify(tx), {
    log,
    pickCsv: async () => {
      const pick = await open({ multiple: false, directory: false, title: t("ser.csvLoad"), filters: [{ name: "CSV", extensions: ["csv", "txt", "tsv"] }] });
      if (!pick) return null;
      return typeof pick === "object" && pick !== null ? (pick as any).path : pick; // Pfad unverändert lesen
    },
    read: async (path: string) => new TextDecoder("utf-8").decode(await readFile(path)),
    create: (m: SerialOptions, csv: Csv | null, n: number) => applyCopies(sel, m, csv, n, log, done),
  });
}
