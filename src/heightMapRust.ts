/**
 * HÖHENKARTE IN RUST (src-tauri/src/heightmap.rs)
 *
 * Beim Start eines Jobs rechnet in der App Rust die Z-Werte auf die gemessene Oberfläche um (compensateInRust) – bevor
 * irgendetwas gesendet wird; gesendet wird sein Ergebnis. Lehnt Rust ab (Bogen in anderer Ebene, relative Maße …), wird der
 * Start mit derselben Meldung verweigert wie im Fenster. Ohne Rust, bei sehr langen Programmen oder wenn Rust scheitert,
 * rechnet das Fenster (compensate). Rust schickt dabei selbst nichts an die Maschine.
 * checkCompensate (Vergleich nach dem Job) bleibt für den Fall, dass das Fenster gerechnet hat.
 */
import { checkImport, importInApp, readInRust } from "./importers/importRust";
import { compensate, type Compensated, type HeightMap } from "./heightMap";
import { t } from "./i18n/i18n";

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

/** so lange Programme rechnet das Fenster (der ganze Text müsste zweimal über die Brücke) */
const RUST_MAX_LINES = 300_000;

/**
 * Umrechnen für den Job: in der App Rust, sonst das Fenster. Wirft wie compensate() einen Fehler mit key/line und
 * übersetztem Text, wenn das Programm nicht umgerechnet werden kann. via: wer gerechnet hat (für den Vergleich danach)
 */
export async function compensateInRust(lines: string[], m: HeightMap): Promise<Compensated & { via: "rust" | "window" }> {
  if (!importInApp() || lines.length > RUST_MAX_LINES) return { ...compensate(lines, m), via: "window" };
  type Ans = { lines: string[]; origin: number[]; outside: number } | { error: string; line: number };
  const job = { lines, map: { x0: m.x0, y0: m.y0, dx: m.dx, dy: m.dy, nx: m.nx, ny: m.ny, z: m.z.slice() } };
  const r = await readInRust<Ans | null>("height_map_check", { job }, () => null, {
    usable: x => !!x && ("error" in x ? typeof x.error === "string" && Number.isInteger(x.line)
      : Array.isArray(x.lines) && Array.isArray(x.origin) && x.origin.length === x.lines.length && x.lines.every(l => typeof l === "string")
        && x.origin.every(i => Number.isInteger(i) && i >= 0 && i < lines.length) && Number.isInteger(x.outside))
  });
  if (!r) return { ...compensate(lines, m), via: "window" };
  if ("error" in r) throw Object.assign(new Error(t(r.error, { n: r.line + 1 })), { key: r.error, line: r.line });
  return { lines: r.lines, origin: r.origin, outside: r.outside, via: "rust" };
}
