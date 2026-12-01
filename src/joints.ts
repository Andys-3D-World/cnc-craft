/**
 * HOLZVERBINDUNGEN für die Fräse (und den Laser): zwei Bretter, die genau ineinanderpassen (Fenster: editor/jointGen.ts)
 *
 * Die Verbindung selbst rechnet nur noch Rust (src-tauri/src/joints.rs – in der App und als WebAssembly). Hier bleiben
 * Arten, Freistiche (Dogbones), Ecken und der Versatz von Flächen, die andere Teile noch brauchen.
 *
 *   finger    Fingerzinken für eine Ecke (90°): Teil A und B haben abwechselnd Finger und Schlitze, Tiefe = Materialdicke.
 *             Innenecken bekommen Dogbones (Kreis mit Fräser-Radius auf der Winkelhalbierenden) oder T-Bones (Kreis
 *             in der Schlitz-Flanke) – sonst bleibt dort der Fräser-Radius stehen und die Finger passen nicht hinein.
 *   dovetail  Schwalbenschwanz in der Fläche: zwei Platten Stoß an Stoß verbinden (z. B. größer als das Bett).
 *             Alle Außenecken werden mit Fräser-Radius + Spiel gerundet; die Innenecken rundet der Fräser selbst
 *             (kleinerer Radius) – so passt es ohne Dogbones.
 * Spiel: jedes Teil wird um Spiel/2 kleiner (Finger schmaler, Schlitze breiter → zusammen genau das Spiel).
 *
 * Nur Geometrie (Tests: `npm test`). Alles in mm, Y nach oben. Die Fuge liegt bei x = 0, Breite von y = 0 bis W.
 * Teil A liegt links (x < 0), Teil B rechts (x > 0); Längen gelten ab der Fuge. Beim Fingerzinken liegen die Finger
 * von B flach in den Schlitzen von A (x = −t … 0) – so sieht man, wie es zusammengehört.
 */
import polygonClipping from "polygon-clipping";
import type { MultiPolygon, Polygon } from "polygon-clipping";
import { offsetPolygon } from "./polyOffset.ts";

export type XY = [number, number];
export type JointKind = "finger" | "dovetail";
export const JOINT_KINDS: JointKind[] = ["finger", "dovetail"];
export type Relief = "dogbone" | "tbone" | "none";
export const RELIEFS: Relief[] = ["dogbone", "tbone", "none"];

export interface JointOptions {
  kind: JointKind;
  width: number;       // Breite der Fuge W (mm)
  thickness: number;   // Materialdicke (Fingerzinken: Tiefe)
  count: number;       // Finger bzw. Schwalbenschwänze
  lengthA: number;     // Länge Teil A (ohne Zinken)
  lengthB: number;     // Länge Teil B
  tool: number;        // Fräser-Ø (0 = Laser, keine Rundung/Dogbones)
  clearance: number;   // Spiel (mm)
  relief: Relief;      // Fingerzinken: Innenecken
  angle: number;       // Schwalbenschwanz: Flankenwinkel (°)
  depth: number;       // Schwalbenschwanz: Tiefe (mm)
}

export interface JointResult { a: MultiPolygon; b: MultiPolygon; segments: number; bones: number; warnings: string[] }

const close = (pts: XY[]): XY[] => [...pts, [pts[0][0], pts[0][1]]];

/** Fläche um d versetzen (> 0 größer, < 0 kleiner) – Außenring und Löcher */
export function offsetArea(m: MultiPolygon, d: number): MultiPolygon {
  if (Math.abs(d) < 1e-9) return m;
  const parts: MultiPolygon[] = [];
  for (const poly of m) {
    const outer = offsetPolygon(poly[0].slice(0, -1).map(([x, y]) => ({ x, y })), d, 0.01).map(l => close(l.map(p => [p.x, p.y] as XY)));
    if (!outer.length) continue;
    const polys = outer.map(r => [r] as Polygon);
    let res: MultiPolygon = polygonClipping.union(polys[0], ...polys.slice(1));
    for (const hole of poly.slice(1)) {
      const h = offsetPolygon(hole.slice(0, -1).map(([x, y]) => ({ x, y })), -d, 0.01).map(l => close(l.map(p => [p.x, p.y] as XY)));
      if (h.length) res = polygonClipping.difference(res, ...h.map(r => [r] as Polygon));
    }
    parts.push(res);
  }
  return parts.length ? polygonClipping.union(parts[0], ...parts.slice(1)) : [];
}



