/** SVG-PFADE AUS RUST (importsvg.rs): taugt die Antwort für einen Pfad? (eigene Datei ohne Abhängigkeiten, für den Test) */
const finite = (v: unknown) => typeof v === "number" && Number.isFinite(v);

/** Teilpfade mit endlichen Punkten und closed als Wahrheitswert */
export function subsOk(x: unknown): boolean {
  return Array.isArray(x) && x.every((s: any) => s && typeof s.closed === "boolean" && Array.isArray(s.pts) && s.pts.every((p: any) => p && finite(p.x) && finite(p.y)));
}
