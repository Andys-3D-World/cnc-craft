/**
 * HÖHENKARTE IN RUST, MIT DEM TYPESCRIPT GEPRÜFT (src-tauri/src/heightmap.rs)
 *
 * Gesendet wird immer, was compensate() im Fenster umgerechnet hat. Rust rechnet dasselbe nach und das Fenster vergleicht –
 * aber nie, während ein Job läuft oder pausiert: der Vergleich wartet, bis die Maschine fertig ist (busy() = false), und
 * nur für Programme bis 20 000 Zeilen. Rust schickt dabei nichts an die Maschine. Eine Abweichung steht nur in der Konsole
 * des Fensters (und beim Entwickeln im Terminal). Vorschau im Browser und Tests: nichts wird geprüft.
 */
import { checkImport, importInApp } from "./importers/importRust";
import type { Compensated, HeightMap } from "./heightMap";

const MAX_LINES = 20000, MAX_OUT = 200000, WAIT_MS = 5000;
let pending: ReturnType<typeof setTimeout> | null = null;

/** Ergebnis von compensate (oder sein Fehler) später mit Rust vergleichen; wartet nicht und hält nichts auf */
export function checkCompensate(lines: string[], m: HeightMap, result: Compensated | { error: string; line: number }, busy: () => boolean) {
  if (!importInApp() || lines.length > MAX_LINES || ("lines" in result && result.lines.length > MAX_OUT)) return;
  const job = { lines: lines.slice(), map: { x0: m.x0, y0: m.y0, dx: m.dx, dy: m.dy, nx: m.nx, ny: m.ny, z: m.z.slice() } };
  const want = "lines" in result ? { lines: result.lines.slice(), origin: result.origin.slice(), outside: result.outside } : { error: result.error, line: result.line };
  if (pending) clearTimeout(pending);
  const later = () => {
    pending = null;
    if (busy()) { pending = setTimeout(later, WAIT_MS); return; }
    checkImport("height_map_check", { job }, want);
  };
  pending = setTimeout(later, WAIT_MS);
}
