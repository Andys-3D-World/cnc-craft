/**
 * DIALOGE „Laser-Ebene“ und „Plasma-Schnitt“ (neu / bearbeiten) als HTML – ohne Fenster, damit es auch in Tests läuft.
 * Gebaut nur in Rust (src-wasm/layerdlg.rs, Befehle layer_dlg und cut_dlg). Zahlen, die JSON nicht tragen kann (NaN,
 * unendlich), zeigt der Dialog als 0. Antwortet Rust nicht, öffnet sich der Dialog nicht (Fehler, bevor etwas angezeigt wird).
 * NUR DAS HTML: Felder lesen, Farbe wählen, Speichern und Löschen bleiben in laserLayers.ts / plasmaCuts.ts.
 * tests/layerDlgRust.test.ts
 */
import { rustNow } from "../wasm/rustNow.ts";

export type Tr = (key: string) => string;

/** colors: LAYER_COLORS, kinds: FILL_KINDS (aus laserLayers.ts) */
export interface LayerDlgIn {
  isNew: boolean; canDelete: boolean; colors: readonly string[]; kinds: readonly string[];
  l: {
    name: string; color: string; mode: string; power: number; speed: number; passes: number; interval: number; angle: number;
    fillKind?: string; fillPower: number; fillSpeed: number; leadIn: number; overcut: number; zStep: number; air?: boolean;
  };
}
export interface CutDlgIn {
  isNew: boolean; canDelete: boolean; colors: readonly string[];
  c: { name: string; color: string; speed: number; kerf: number; pierceHeight: number; pierceDelay: number; cutHeight: number; leadIn: number; leadOut: number };
}

const NUM_L = ["power", "speed", "passes", "interval", "angle", "fillPower", "fillSpeed", "leadIn", "overcut", "zStep"] as const;
const NUM_C = ["speed", "kerf", "pierceHeight", "pierceDelay", "cutHeight", "leadIn", "leadOut"] as const;
const fin = (x: unknown) => (typeof x === "number" && Number.isFinite(x) ? x : 0);

/** Texte, die die Dialoge brauchen (für Rust) */
function texts(tr: Tr, keys: string[]): Record<string, string> {
  const o: Record<string, string> = {};
  for (const k of keys) o[k] = tr(k);
  return o;
}
const layerKeys = (kinds: readonly string[]) => ["laser.newTitle", "laser.editTitle", "laser.name", "laser.color", "laser.modeLabel", "laser.mode.line", "laser.mode.fill",
  "laser.mode.fill+line", "laser.power", "laser.speed", "laser.passes", "laser.interval", "laser.angle", "laser.fillKindTip", "laser.fillKind",
  ...kinds.map(k => "laser.fillKind." + k), "laser.fillPower", "laser.fillSpeed", "laser.leadIn", "laser.leadInTip", "laser.overcut",
  "laser.overcutTip", "laser.zStep", "laser.zStepTip", "laser.air", "laser.dlgHint", "dlg.cancel", "tool.create", "tool.save"];
const CUT_KEYS = ["plasma.newTitle", "plasma.editTitle", "laser.name", "plasma.namePh", "laser.color", "laser.speed", "plasma.kerf",
  "plasma.pierceHeight", "plasma.pierceDelay", "plasma.cutHeight", "plasma.leadIn", "plasma.leadOut", "plasma.dlgHint", "dlg.cancel",
  "tool.create", "tool.save"];

/** Werte so bereinigen, dass JSON sie trägt */
function clean<T extends Record<string, unknown>>(o: T, keys: readonly string[]): T {
  const r: Record<string, unknown> = { ...o, name: String(o.name ?? ""), color: String(o.color ?? "") };
  for (const k of keys) r[k] = fin(o[k]);
  return r as T;
}
function ask(cmd: string, a: unknown, must: string): string {
  const r = rustNow<{ html: string }>(cmd, a);
  if (r && typeof r.html === "string" && r.html.includes(must)) return r.html;
  throw new Error(cmd + ": no answer from Rust (WebAssembly)");
}

/** Laser-Ebene */
export function layerDlgHtml(tr: Tr, d: LayerDlgIn): string {
  const l = clean(d.l, NUM_L);
  l.mode = String(d.l.mode ?? "");
  return ask("layer_dlg", { ...d, l, tx: texts(tr, layerKeys(d.kinds)) }, 'id="ll-ok"');
}

/** Plasma-Schnitt */
export function cutDlgHtml(tr: Tr, d: CutDlgIn): string {
  return ask("cut_dlg", { ...d, c: clean(d.c, NUM_C), tx: texts(tr, CUT_KEYS) }, 'id="pc-ok"');
}
