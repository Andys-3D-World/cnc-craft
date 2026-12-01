/**
 * Rusts neue Fassung einer Liste übernehmen – an Ort und Stelle (dieselben Objekte, nur ihre Felder), damit Verweise
 * darauf gültig bleiben. Nur wenn Rust dieselben Formen in derselben Reihenfolge liefert; sonst false (der Aufrufer entscheidet)
 */
export function takeOver(list: any[], got: unknown): boolean {
  if (!Array.isArray(got) || got.length !== list.length || !got.every((g, i) => g && typeof g === "object" && g.id === list[i]?.id)) return false;
  list.forEach((s, i) => {
    const g = got[i] as Record<string, unknown>;
    for (const k of Object.keys(s)) if (!(k in g)) delete s[k];
    Object.assign(s, g);
  });
  return true;
}
