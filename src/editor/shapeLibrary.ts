/**
 * FORMEN-BIBLIOTHEK: fertige Formen zum Einfügen (Grundformen, Sterne, Symbole, Maker-Teile)
 *
 * Jede Form ist ein SVG-Pfad in einem 100 × 100-Feld (y nach unten, wie in SVG). Mehrere
 * geschlossene Teilpfade = Löcher (z. B. Ring, Anhänger mit Loch) – der normale SVG-Import
 * erkennt sie und setzt außen/innen. Eingefügt wird in der gewählten Größe mitten aufs Bett.
 * Alle Pfade sind selbst gezeichnet oder berechnet – keine fremden Grafiken. Die Pfade rechnet Rust (src-wasm/shapelib.rs, Befehl
 * shape_lib); hier bleibt nur das Fenster und das einmalige Holen der Liste.
 */
import { keysWithPrefix, t } from "../i18n/i18n";
import { bedSizeMm } from "./editorState";
import { loadRustUi } from "../rustUi";
import { rustOnly } from "../wasm/rustNow.ts";

export interface LibShape { id: string; cat: string; d: string }

let shapes: LibShape[] | null = null;
/** Alle fertigen Formen (aus Rust, einmal geholt – nicht beim Laden der Datei) */
export const shapeList = (): LibShape[] => shapes ??= rustOnly<LibShape[]>("shape_lib", {}, "shape_lib", r => r.shapes);

// =====================================================================
// FENSTER: Form anklicken = einfügen
// =====================================================================

const KEY_SIZE = "cnc_craft_shape_lib_size";

function savedSize(): number {
  let size = 50;
  try { const v = parseFloat(localStorage.getItem(KEY_SIZE) || ""); if (v > 0) size = v; } catch { /* egal */ }
  return size;
}
function saveSize(v: number) { try { localStorage.setItem(KEY_SIZE, String(v)); } catch { /* egal */ } }
/** Form einlesen (Datei kommt fertig aus Rust) und melden */
async function insertShape(file: string, svg: string, name: string, size: number, log: (s: string) => void) {
  const { importBytes } = await import("../importers/importManager");
  await importBytes(file, new TextEncoder().encode(svg));
  log(t("sl.inserted", { name, size }));
}

export function openShapeLibrary(log: (s: string) => void) {
  // Fenster, Formen und Datei aus Rust (src-ui/slw.rs, src-wasm/shapelib.rs)
  void loadRustUi().then(ui => {
    document.getElementById("sl-dialog-overlay")?.remove();
    const texts = Object.fromEntries([...keysWithPrefix("sl."), "dlg.close"].map(k => [k, t(k)]));
    const bed = bedSizeMm();
    ui!.open_shape_lib(JSON.stringify(texts), JSON.stringify({ size: savedSize(), bedW: bed.w, bedH: bed.h }), {
      insert: (file: string, svg: string, name: string, size: number) => { void insertShape(file, svg, name, size, log); },
      size: (v: number) => saveSize(v),
    });
  });
}
