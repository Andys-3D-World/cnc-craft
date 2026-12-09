/**
 * Kleine Helfer für Knoten, die das Fenster selbst rechnet (Verschachteln, Text in Umriss-Schriften).
 */
import { cloneShape, newId, groupBounds, translateShape } from "../shapeTransform";

export const num = (v: any, d = 0) => (Number.isFinite(+v) ? +v : d);

/** Kopien mit neuen IDs; Gruppen bleiben zusammen, bekommen aber eigene Kennungen */
export function fresh(list: any[]): any[] {
  const gmap = new Map<string, string>();
  return list.map(s => {
    const c = s.type === "image" ? cloneImage(s) : cloneShape(s);
    c.id = newId();
    delete c.gen; // Kopie ist kein Generator-Lauf mehr
    delete c.link; delete c.linkFrame; // und keine verknüpfte Kopie
    if (c.groupId) {
      if (!gmap.has(c.groupId)) gmap.set(c.groupId, "grp-" + newId());
      c.groupId = gmap.get(c.groupId);
    }
    return c;
  });
}

/** Bild-Form kopieren, ohne die (große) Bild-Adresse durch JSON zu schicken */
function cloneImage(s: any): any {
  const src = s.img?.src || "";
  const c = JSON.parse(JSON.stringify({ ...s, img: { ...s.img, src: "" } }));
  c.img.src = src;
  return c;
}

/** Linke untere Ecke auf den Nullpunkt schieben (wie Rechteck und Kreis) */
export function toOrigin(list: any[]): any[] {
  const b = groupBounds(list);
  if (b) for (const s of list) translateShape(s, -b.minX, -b.minY);
  return list;
}
