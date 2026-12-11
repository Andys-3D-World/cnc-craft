/**
 * DREHBANK: Einstellungen, Kontur aus der Zeichnung und fertiges Programm. Plan (für die Ansicht) und Programm rechnet
 * nur Rust (lathe.rs); turn.ts hat nur noch Typen, Vorgaben und die Werkzeug-Form für das Fenster.
 * Die Zeichnung ist die halbe Kontur von der Seite: waagerecht = Drehachse, rechts = Planfläche (Z0), links = Futter.
 */
import { t, ascii, keysWithPrefix, tMm } from "../i18n/i18n";
import { askRust, askRustNow, buildJob, refusalText, withOwnLines, type Asked } from "../gcodeRust";
import { planFromRust, type RustLathePlan } from "./latheRust";
import { rustNow, rustOnly } from "../wasm/rustNow";
import type { LatheJob, LatheOut, LathePlan, LatheTool } from "./turn";

const KEY = "cnc_craft_lathe", KEY_TOOLS = "cnc_craft_lathe_tools";
export interface LatheSettings { job: LatheJob; out: LatheOut; material: string; watt: number; post: "front" | "rear"; axis: "bottom" | "middle" | "zero"; profile: string[] }

/** Einstellungen, Werkzeuge, Kontur und Auftrag rechnet Rust (src-wasm/latheset.rs) */
const ask = <T>(op: string, args: object): T => rustOnly<T>("lathe_set", { op, ...args }, "lathe " + op);
const read = (k: string) => { try { return JSON.parse(localStorage.getItem(k) || "null"); } catch { return null; } };
const keep = (k: string, v: unknown) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* egal */ } };
/** gefüllt von initLathe() beim Start (Rust räumt Gespeichertes auf) */
export let latheSettings: LatheSettings;
export let latheTools: LatheTool[] = [];
/** beim Start, sobald Rust geladen ist (main.ts) */
export function initLathe() {
  latheSettings = ask("clean", { raw: read(KEY) });
  latheTools = ask("tools", { raw: read(KEY_TOOLS) });
}
export function saveLathe() { keep(KEY, latheSettings); }
export function setLatheSettings(raw: any) { latheSettings = ask("clean", { raw: raw ?? null }); saveLathe(); }
export function setLatheTools(list: LatheTool[]) { latheTools = ask("tools", { raw: list }); keep(KEY_TOOLS, latheTools); window.dispatchEvent(new Event("cnc-lathe-tools")); }
/** Sicherung: Liste ausgeben und wieder einlesen (hinzufügen überspringt gleiche, ersetzen tauscht alles). Ergebnis: Anzahl übernommener */
export const exportLatheLibrary = () => ({ tools: latheTools.map(x => ({ ...x })) });
export function importLatheLibrary(data: { tools: any[] }, replace: boolean): number {
  const r = ask<{ n: number; tools: LatheTool[] | null }>("import", { data: data ?? null, have: latheTools, replace });
  if (r.tools) setLatheTools(r.tools);
  return r.n;
}

/** Auftrag für lathe.rs: Formen der Kontur (die übernommenen, sonst alles in der Zeichnung), Einstellungen, Werkzeuge, Kommentare */
const rustJob = (shapes: any[], s: LatheSettings, tools: LatheTool[]): Record<string, unknown> => ask("job", {
  shapes, s, tools: tools.map(x => ({ ...x, name: ascii(x.name) })),
  texts: Object.fromEntries(keysWithPrefix("lathe.gc.").map(k => [k.slice(9), ascii(tMm(k))])),
});

/** Der Plan für die Ansicht (Bahnen, Kontur, Rohteil, Laufzeit, Meldungen) – gerechnet in Rust (lathe.rs, als WebAssembly) */
export function planFromDesign(shapes: any[], s = latheSettings, tools = latheTools): LathePlan {
  const r = rustNow<RustLathePlan>("lathe_plan", { job: rustJob(shapes, s, tools) });
  if (!r || !Array.isArray(r.runs)) throw new Error("lathe plan: no answer from Rust (WebAssembly)");
  return planFromRust(r, s.job, tools);
}
const opName = (plan: { op: number }, s: LatheSettings) => (plan.op >= 0 ? t("lathe.op." + s.job.ops[plan.op].kind) + ": " : "");
/** Meldungen als Sätze, harte zuerst */
export function issueTexts(plan: LathePlan, s = latheSettings): { hard: string[]; soft: string[] } {
  const txt = (i: LathePlan["issues"][number]) => opName(i, s) + t("lathe.err." + i.code, { v: i.v ?? "" });
  return { hard: plan.issues.filter(i => i.hard).map(txt), soft: plan.issues.filter(i => !i.hard).map(txt) };
}
type Made = { gcode: string | null; issues: { code: string; op: number; v?: number | null; hard: boolean }[]; runs: number };
export interface LatheResult { gcode: string | null; warnings: string[]; notes: string[]; refused?: string }
/** Rust rechnet Bahnen und G-Code (lathe.rs), hier werden aus den Meldungen nur Sätze. Ohne Antwort gibt es keinen G-Code */
const made = (a: Asked<Made>, s: LatheSettings): LatheResult => {
  if (!a.ok) return { gcode: null, warnings: [refusalText(a.no, t)], notes: [], refused: a.no };
  const issues = a.r.issues.map(i => ({ ...i, v: i.v ?? undefined }));
  const txt = issueTexts({ issues } as unknown as LathePlan, s), hard = issues.some(i => i.hard);
  // eigene G-Code-Zeilen (gcodelines.rs)
  const { gcode, own } = a.r.gcode ? withOwnLines(a.r.gcode, "lathe", [`(${ascii(tMm("gc.own"))})`, `(${ascii(tMm("gc.ownEnd"))})`]) : { gcode: null, own: null };
  if (own?.bad) txt.soft.push(t("glines.bad"));
  return { gcode, warnings: hard ? txt.hard : !a.r.runs ? [t("lathe.nothing")] : txt.soft, notes: own && !own.bad ? [t("glines.in")] : [] };
};
const jobNow = (shapes: any[], s: LatheSettings) => buildJob(() => ({ job: rustJob(shapes, s, latheTools) }));
/** Drehbank-G-Code sofort (Rust als WebAssembly) */
export function latheGcodeFromDesign(shapes: any[]): LatheResult {
  const s = latheSettings;
  return made(askRustNow<Made>("lathe_generate", jobNow(shapes, s), j => j), s);
}
/** Drehbank-G-Code: in der App über die Brücke */
export async function latheGcode(shapes: any[]): Promise<LatheResult> {
  const s = latheSettings;
  return made(await askRust<Made>("lathe_generate", jobNow(shapes, s), j => j), s);
}
