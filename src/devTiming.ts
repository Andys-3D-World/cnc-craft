/**
 * SPUREN FÜR HÄNGER (nur beim Entwickeln in der App): misst einen Schritt und schreibt ins Terminal, wenn er das Fenster
 * länger als `min` ms aufgehalten hat – so lässt sich ein „window: no frame for … ms“ einem Schritt zuordnen.
 * Im fertigen Programm und in der Browser-Vorschau läuft nur fn(), ohne Messen.
 */
const DEV = !!(import.meta as any).env?.DEV;
const IN_APP = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function slow<T>(label: string, fn: () => T, min = 30): T {
  if (!DEV || !IN_APP) return fn();
  const t0 = performance.now();
  const r = fn();
  const ms = performance.now() - t0;
  if (ms >= min) void import("@tauri-apps/api/core").then(({ invoke }) => invoke("dev_log", { text: `slow: ${label} ${Math.round(ms)} ms` })).catch(() => {});
  return r;
}
