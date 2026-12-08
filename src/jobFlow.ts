/**
 * VOM ENTWURF ZUR MASCHINE
 *
 * „Zur Maschine“ macht aus der Zeichnung den Job und zeigt ihn in der Simulation. Gestartet wird nie von selbst:
 * Start bleibt immer ein eigener Klick. Vor dem Start wird geprüft, ob der Job noch zur Zeichnung passt.
 * Der Ablauf (bauen, Fragen, Vergleich vor dem Start) ist in Rust (src-ui/jobflow.rs); hier nur die Brücke.
 * Ohne Rust-Oberfläche wird kein Job gebaut und keiner gestartet (alles false).
 */
import { generateGcodeChecked, generateGcodeFull } from "./cam";
import { loadGcodeFromText, streamState } from "./machineStream";
import { t } from "./i18n/i18n";
import { askChoice } from "./ui/unsavedDialog";
import { lintKindOf } from "./gcodeLint";
import { lintInRust } from "./gcodeLintRust";
import { getMachineMode } from "./machineMode";
import { laserSettings } from "./laserLayers";
import { rotary } from "./rotary";
import { activeSetup, twoSidedFingerprint } from "./twoSidedJob";
import { viewSide, bedName, bedPiece } from "./editor/beds";
import { isSplitSource, pieceState } from "./splitJob";
import type { Side } from "./twoSided";
import { slow } from "./devTiming";
import { loadRustUi, rustUiNow } from "./rustUi";

type Log = (s: string) => void;

const host = {
  t: (k: string, v?: Record<string, string | number>) => t(k, v), generateGcodeChecked, generateGcodeFull, loadGcodeFromText, streamState,
  askChoice, lintKindOf, lintInRust, getMachineMode, laserSettings, rotary, activeSetup, twoSidedFingerprint, viewSide, bedName, bedPiece,
  isSplitSource, pieceState, slow,
};

let inited = false;
function ui(): any | null {
  const u = rustUiNow();
  if (u && !inited) { inited = true; u.jobflow_init(host); }
  return u;
}
async function uiWait(): Promise<any | null> {
  return ui() ?? (await loadRustUi(), ui());
}
// Job geladen / Job fertig mithören (wie bisher gleich beim Laden)
void loadRustUi().then(() => ui());

/** Zweiseitig: Seite des geladenen Jobs, wenn er aus der Zeichnung gebaut wurde (sonst null) */
export function loadedJobSide(): Side | null {
  return ui()?.jobflow_loaded_side() ?? null;
}

/** Name des Programms aus der Zeichnung – bei „Zweiseitig fräsen“ mit der gezeigten Seite */
export function designLabel(): string {
  return ui()?.jobflow_design_label() ?? t("sim.currentDesign");
}

/** Zeichnung als Job bereitlegen. true = Job liegt bereit. Startet nichts – Start bleibt ein eigener Klick. */
export async function buildJob(shapes: any, log: Log): Promise<boolean> {
  const u = await uiWait();
  return u ? await u.jobflow_build(shapes, log) : false;
}

/** Großes Teil teilen: fragen, bevor aus dem falschen Bett ein Programm wird (für „Zur Maschine“ und „G-Code speichern“) */
export async function splitOk(): Promise<boolean> {
  const u = await uiWait();
  return u ? await u.jobflow_split_ok() : false;
}

/** Zweiseitig, Rückseite: vor dem Bauen fragen, ob das Rohteil gewendet auf den Stiften liegt. Ohne Ja kein Job. */
export async function okToBuild(): Promise<boolean> {
  const u = await uiWait();
  return u ? await u.jobflow_ok_to_build() : false;
}

/**
 * Vor dem Start: Passt der Job noch zur Zeichnung? Sonst fragen.
 * false = nicht starten. Neu erstellen startet ebenfalls nicht: den neuen Job soll man sich erst ansehen.
 */
export async function okToStart(shapes: any, log: Log, onRebuilt: () => void): Promise<boolean> {
  const u = await uiWait();
  return u ? await u.jobflow_ok_to_start(shapes, log, onRebuilt) : false;
}
