/**
 * GROSSES TEIL TEILEN – Bindeglied zwischen der Geometrie (seamSplit.ts), den Werkzeugen und den Betten.
 *
 * Das Original bleibt auf seinem Bett (dort stehen die Fugen), jedes Stück bekommt ein eigenes Bett A1, B1 …
 * Die Stücke sind ganz normale Formen: G-Code, Simulation und Prüfung arbeiten mit ihnen wie mit jeder Zeichnung.
 * „Neu erzeugen“ ersetzt die Formen der Stück-Betten. Wird das Original danach geändert (oder ein Fräser),
 * passen die Stücke nicht mehr dazu – das merkt pieceState() am Fingerabdruck und warnt vor dem Fräsen.
 *
 * Der Ablauf ist in Rust (src-ui/splitjob.rs); hier nur die Brücke. Gerechnet wird das Teilen in Rust
 * (splitpieces.rs, seamsplit.rs). Solange die Rust-Oberfläche fehlt, gibt es kein Teilen (null / false).
 */
import { piecesFromSummary, placeAtCorner, splitDrawing, splitFingerprint, splitJobForRust, type SplitKind, type SplitOptions, type SplitResult, type SplitSetup } from "./seamSplit";
import { beamSplitOptions, beamsNow } from "./splitBeamRust";
import { cropImage } from "./raster/imageShape";
import { activeTool, cutDiameter, getTool, getTools, CONE_TYPES } from "./toolLibrary";
import { bedSizeMm } from "./editor/editorState";
import { activeBed, applyPieces, bedPiece, bedShapes, bedSplit, pieceBeds, setBedSplit, splitSource } from "./editor/beds";
import { MM_TO_PIXEL } from "./shapeTransform";
import { getMachineMode } from "./machineMode";
import { rotary } from "./rotary";
import { importInApp, readInRust } from "./importers/importRust";
import { loadRustUi, rustUiNow } from "./rustUi";

let inited = false;

const host = {
  piecesFromSummary, placeAtCorner, splitDrawing, splitFingerprint, splitJobForRust, beamSplitOptions, beamsNow, cropImage,
  activeTool: () => activeTool, cutDiameter, getTool, getTools, CONE_TYPES, bedSizeMm,
  activeBed, applyPieces, bedPiece, bedShapes, bedSplit, pieceBeds, setBedSplit, splitSource,
  MM_TO_PIXEL, getMachineMode, rotary, importInApp, readInRust,
};

function ui(): any | null {
  const u = rustUiNow();
  if (u && !inited) { inited = true; u.sj_init(host); }
  return u;
}
void loadRustUi().then(() => ui());

/** Womit gerade geschnitten wird */
export function splitKind(): SplitKind {
  const u = ui();
  if (u) return u.sj_kind();
  const m = getMachineMode(); return m === "lathe" ? "mill" : m === "plotter" ? "laser" : m;
}

/** Einstellungen fürs Teilen – je nach Maschinen-Art (shapes und setup braucht nur der Laser: Schneid-Ebenen) */
export function splitOptions(shapes: any[], setup: Pick<SplitSetup, "cutLayers"> | null): SplitOptions | null {
  return ui()?.sj_options(shapes, setup) ?? null;
}

/** Warum das Teilen hier nicht geht (Text-Schlüssel) oder null */
export function splitBlocked(): string | null {
  const u = ui();
  if (!u) return "rust.uiMissing";
  return u.sj_blocked();
}

export function computeSplit(shapes: any[], setup: SplitSetup): SplitResult | null {
  return ui()?.sj_compute(shapes, setup) ?? null;
}

/** Stücke des aktiven Bettes (Original) erzeugen bzw. erneuern. Jedes Stück liegt danach an der Ecke seines Bettes */
export async function makePieces(setup: SplitSetup, shapes: any[], r: SplitResult): Promise<number> {
  const u = ui() ?? (await loadRustUi(), ui());
  if (!u) return 0;
  return await u.sj_make_pieces(setup, shapes, r);
}

export interface PieceState {
  name: string;      // A1 …
  source: number;    // Bett mit dem Original (−1 = gelöscht)
  stale: boolean;    // Original oder Werkzeug seit dem Erzeugen geändert
  setup: SplitSetup | null;
}

/** Ist das Bett ein Stück? Dann: zu welchem Original, und passt es noch dazu */
export function pieceState(i?: number): PieceState | null {
  return ui()?.sj_piece_state(i) ?? null;
}

/** Das aktive Bett ist ein Original, für das Stücke erzeugt wurden */
export function isSplitSource(i?: number): boolean {
  return ui()?.sj_is_source(i) ?? false;
}

/** Aufteilung des Originals, zu dem das aktive Bett gehört (Original oder Stück) – fürs Einrichteblatt */
export function splitOfBed(i?: number): { setup: SplitSetup; shapes: any[]; piece: string | null; stale: boolean } | null {
  return ui()?.sj_split_of_bed(i) ?? null;
}
