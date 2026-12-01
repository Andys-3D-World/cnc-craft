/**
 * HÖHENKARTE IN RUST (src-tauri/src/heightmap.rs)
 *
 * Beim Start eines Jobs rechnet Rust die Z-Werte auf die gemessene Oberfläche um (compensateInRust) – bevor irgendetwas
 * gesendet wird; gesendet wird sein Ergebnis. In der App über die Brücke; sehr lange Programme, ohne App oder wenn die
 * Brücke scheitert: dasselbe Rust sofort als WebAssembly (compensate in heightMap.ts). Lehnt Rust ab (Bogen in anderer
 * Ebene, relative Maße …), wird der Start mit dieser Meldung verweigert. Rust schickt dabei selbst nichts an die Maschine.
 */
import { importInApp, readInRust } from "./importers/importRust";
import { compensate, type Compensated, type HeightMap } from "./heightMap";
import { t } from "./i18n/i18n";

/** so lange Programme rechnet die WebAssembly im Fenster (der ganze Text müsste zweimal über die Brücke) */
const RUST_MAX_LINES = 300_000;

/**
 * Umrechnen für den Job: in der App Rust über die Brücke, sonst Rust als WebAssembly. Wirft wie compensate() einen Fehler
 * mit key/line und übersetztem Text, wenn das Programm nicht umgerechnet werden kann. via: welcher Weg gerechnet hat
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
