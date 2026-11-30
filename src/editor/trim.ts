/**
 * TRIM: Linienstück bis zum nächsten Schnittpunkt entfernen. Gerechnet nur in Rust (src-tauri/src/trim.rs, sofort als
 * WebAssembly); hier werden aus den Abschnitten wieder Formen (piecesFromSpans).
 *
 * Alles läuft über Stationen = Strecke entlang der Kontur. Bögen und Kreise bleiben echte Bögen (für G2/G3), Linien und
 * Polylinien bleiben Polylinien; Kurven (Bézier) verlieren beim Teilen ihre Griffe, die Punkte bleiben auf der Kurve.
 * Schnittpunkte am Ende einer offenen Kontur zählen nicht: aus DXF kommen viele Linien, die sich nur an den Enden berühren.
 */
import { arcGeometry, createArc, createPolyline, shapeToPaths, type Path, type Pt } from "../shapeTransform.ts";
import { rustNow } from "../wasm/rustNow.ts";

/** Toleranz in Welt-Pixeln (0,01 mm), fängt Rundungsfehler aus DXF ab */
export const TRIM_EPS = 0.02;

/** Eigenschaften, die die Teilstücke von der Ausgangsform übernehmen */
const KEEP = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source", "groupId"];

/** Einzelschritt sofort in Rust (trim.rs, WebAssembly); ohne Antwort ein Fehler */
function trimNow<T>(args: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("trim_parts", args);
  if (r === null) throw new Error(`trim_parts ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}
const pathOf = (p: Path): Path => ({ pts: p.pts.map(q => ({ x: q.x, y: q.y })), closed: !!p.closed });

/** Offene Kontur mit gleichem Anfang und Ende wie eine geschlossene behandeln (kommt aus DXF/SVG vor) */
export const normalizePath = (p: Path, eps = TRIM_EPS): Path => trimNow({ op: "normalize", path: pathOf(p), eps });

/** Länge der Kontur */
export const pathLength = (p: Path): number => trimNow({ op: "length", path: pathOf(p) });

/** Stationen, an denen andere Konturen diese schneiden (sortiert, ohne Enden offener Konturen) */
export const intersections = (target: Path, cutters: Path[], eps = TRIM_EPS): number[] =>
  trimNow({ op: "intersections", path: pathOf(target), cutters: cutters.map(pathOf), eps });

/** Nächste Station zu einem Punkt */
export const nearestStation = (p: Path, at: Pt): { s: number; dist: number } => trimNow({ op: "nearest", path: pathOf(p), at: { x: at.x, y: at.y } });

export interface Span { from: number; to: number } // to > length nur bei geschlossenen Konturen (über die Naht)

/** Stück zwischen den Schnittpunkten um s0; null = kein Schnittpunkt */
export const trimSpan = (length: number, closed: boolean, cuts: number[], s0: number): Span | null =>
  trimNow<{ span: Span | null }>({ op: "span", length, closed, cuts, s0 }).span;

/** Was von der Kontur bleibt, wenn span wegfällt */
export const remainingSpans = (length: number, closed: boolean, span: Span, eps = TRIM_EPS): Span[] =>
  trimNow({ op: "remaining", length, closed, span, eps });

/** Punkte der Kontur von span.from bis span.to */
export const slicePath = (p: Path, span: Span): Pt[] => trimNow({ op: "slice", path: pathOf(p), span: { from: span.from, to: span.to } });

/** Eine Form → Teilstücke als neue Formen (eigene Ids). Bogen und Kreis geben echte Bögen zurück */
export function piecesFromSpans(shape: any, path: Path, spans: Span[]): any[] {
  const len = pathLength(path);
  const extra: Record<string, any> = {};
  for (const k of KEEP) if (shape[k] !== undefined) extra[k] = shape[k];
  // Aus geschlossenen Formen wird eine offene Kontur: außen/innen ergibt dann keinen Sinn mehr
  const wasOpen = shape.type === "line" || shape.type === "arc" || (shape.type === "polyline" && !shape.closed);
  const mode = wasOpen ? shape.millingMode || "on-line" : "on-line";
  const withProps = (s: any) => { Object.assign(s, extra); s.millingMode = mode; return s; };
  const out: any[] = [];
  const g = shape.type === "arc" ? arcGeometry(shape) : null;
  for (const sp of spans) {
    if (sp.to - sp.from <= TRIM_EPS) continue;
    if (g) {
      const at = (f: number) => { const a = g.start + g.sweep * f; return { x: g.cx + g.r * Math.cos(a), y: g.cy + g.r * Math.sin(a) }; };
      const a = at(sp.from / len), b = at(sp.to / len), m = at((sp.from + sp.to) / 2 / len);
      out.push(withProps(createArc(a.x, a.y, b.x, b.y, m.x, m.y)));
    } else if (shape.type === "circle") {
      // Die Kreis-Kontur beginnt bei 0° und läuft gegen den Uhrzeigersinn
      const r = Math.abs(shape.w);
      const at = (st: number) => { const a = (st / len) * 2 * Math.PI; return { x: shape.x + r * Math.cos(a), y: shape.y + r * Math.sin(a) }; };
      const a = at(sp.from), b = at(sp.to), m = at((sp.from + sp.to) / 2);
      out.push(withProps(createArc(a.x, a.y, b.x, b.y, m.x, m.y)));
    } else {
      const pts = slicePath(path, sp);
      if (pts.length >= 2) out.push(withProps(createPolyline(pts, false, mode)));
    }
  }
  return out;
}

export interface TrimResult { removed: Pt[]; pieces: any[] }

/**
 * Ein Klick bei `at` auf die Form `shape`: was fällt weg, was bleibt. cuts = fertige Schnittpunkte (zwischengespeichert,
 * die Maus bewegt sich oft). null = kein Schnittpunkt, dann bleibt die Form, wie sie ist.
 */
export function trimShape(shape: any, cutterPaths: Path[], at: Pt, cuts?: number[]): TrimResult | null {
  const raw = shapeToPaths(shape)[0];
  if (!raw || raw.pts.length < 2) return null;
  const path = normalizePath(raw);
  const stations = cuts ?? intersections(path, cutterPaths);
  const len = pathLength(path);
  const span = trimSpan(len, path.closed, stations, nearestStation(path, at).s);
  if (!span) return null;
  return { removed: slicePath(path, span), pieces: piecesFromSpans(shape, path, remainingSpans(len, path.closed, span)) };
}

/** Kontur für trimShape holen (die Schnittpunkte rechnet der Aufrufer nur einmal je Form) */
export function trimTargetPath(shape: any): Path | null {
  const raw = shapeToPaths(shape)[0];
  return raw && raw.pts.length >= 2 ? normalizePath(raw) : null;
}

