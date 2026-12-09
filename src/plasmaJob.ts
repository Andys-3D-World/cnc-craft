/**
 * PLASMA-AUFTRAG FÜR RUST (src-tauri/src/plasmagcode.rs)
 *
 * Der Auftrag entsteht in Rust (src-tauri/src/plasmajob.rs, als WebAssembly): Faltlinien weglassen, Formen ihrem Schnitt
 * zuordnen, je Form schneiden/ankörnen/auslassen (plasmaspot.rs), die Bahnen mit dem halben Schnittspalt versetzen und
 * planen (cutplan.rs). Rust rechnet daraus alles Weitere: Reihenfolge, Ankörnen, Umwege, Abtasten, Einstechen,
 * Höhenregelung, den G-Code-Text. Hier nur, was das Fenster weiß: Schnitt-Einstellungen, Plasma-Einstellungen, die Texte
 * der Sprache und die Größe der Arbeitsfläche. Geprüft gegen tests/fixtures/plasmagcode-cases.json.gz.
 */
import { getCuts, activeCut, plasmaSettings } from "./plasmaCuts";
import { t, tMm } from "./i18n/i18n";
import { bedSizeMm } from "./editor/editorState";
import { rustNow } from "./wasm/rustNow";
import { notePlasmaPlan, planRecording } from "./planRust";

/** gleiche Zahl wie JOB_VERSION in plasmagcode.rs – ändern, wenn sich der Auftrag ändert */
export const PLASMA_JOB_VERSION = 1;

// die Texte, die der G-Code braucht (Rust macht sie kommentar-tauglich), und die Hinweise
const TEXTS = ["gc.unitMm", "gc.absolute", "pgc.torchOffStart", "pgc.thcOff", "pgc.thcHal", "pgc.header", "gc.safeZ", "gc.avoid",
  "pgc.probeSkip", "pgc.probe", "pgc.probeSet", "pgc.thcOn", "pgc.spread", "gc.orderOpt", "pgc.spot", "pgc.pierceHeight", "pgc.torchOn",
  "pgc.spotTime", "pgc.torchOff", "pgc.pierce", "pgc.smallHole", "gc.tab", "pgc.pierceDelay", "pgc.cutHeight", "pgc.antiDive",
  "pgc.smallHoles", "pgc.spots", "pgc.probesSaved", "pgc.skipped", "pgc.probeClear", "gc.park", "gc.end", "pgc.cut"];
const WARN_KEYS = ["fold.plasmaSkipped", "pgw.thcProbe", "pgw.probeSkipThc", "pgw.tooSmall", "pgw.leadShort", "cut.plasmaDir", "cut.startInTab", "pgw.skipped"];

/** Was Rust für den Auftrag braucht (record: die Pläne je Form zurückgeben, für tests/cutPlanRust.test.ts) */
export function plasmaJobArgs(all: any[], record = false) {
  const cuts = getCuts();
  return {
    shapes: all, cuts, fallback: (activeCut ?? cuts[0])?.id ?? null, settings: plasmaSettings,
    // Arbeitsfläche: Umwege bleiben darauf (ohne Seite, z. B. in Tests, keine Grenze)
    bed: typeof document !== "undefined" ? bedSizeMm() : null,
    tmm: Object.fromEntries(TEXTS.map(k => [k, tMm(k)])),
    warnTexts: Object.fromEntries(WARN_KEYS.map(k => [k, t(k)])),
    record,
  };
}

export function plasmaJob(all: any[]): Record<string, unknown> | { no: string } {
  const rec = planRecording();
  const r = rustNow<{ job?: Record<string, unknown>; no?: string; record?: { input: unknown; plan: unknown }[] }>("plasma_job", plasmaJobArgs(all, rec));
  if (!r) throw new Error("plasma job: no answer from Rust (WebAssembly)");
  // beim Erzeugen des G-Codes: die Planung je Form für den festgehaltenen Test merken (planRust.ts)
  if (rec) for (const x of r.record ?? []) notePlasmaPlan(x.input, x.plan);
  return r.job ?? { no: r.no ?? "no job" };
}
