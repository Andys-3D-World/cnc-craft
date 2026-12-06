/**
 * Abschnitt „Meine Vorlagen“ in den Material-Vorlagen von Laser und Plasma (Daten: ownPresets.ts).
 * Oben: eine Ebene / einen Schnitt aus der Bibliothek als Vorlage speichern. Darunter die eigenen Vorlagen mit ＋ / 🗑.
 */
import { t } from "../i18n/i18n";
import { OwnKind, ownPresets, addOwnPreset, removeOwnPreset } from "../ownPresets";

export interface OwnSource { id: string; name: string; values: object }

/** Daten und Aktionen für das Rust-Fenster, gezeichnet wird in Rust (src-ui/presets.rs) */
export function ownPresetHost(kind: OwnKind, sources: () => OwnSource[],
  info: (data: Record<string, unknown>) => string, apply: (label: string, data: Record<string, unknown>) => void) {
  return {
    ownData: () => JSON.stringify({
      sources: sources().map(s => ({ id: s.id, name: s.name })),
      own: ownPresets(kind).map(p => ({ id: p.id, label: p.label, info: info(p.data) })),
    }),
    /** gibt true, wenn gespeichert (dann neu zeichnen) */
    ownStore: (id: string) => {
      const s = sources().find(x => x.id === id);
      if (!s) return false;
      addOwnPreset(kind, s.name, s.values);
      return true;
    },
    ownApply: (id: string) => { const p = ownPresets(kind).find(x => x.id === id); if (p) apply(p.label, p.data); },
    ownDel: (id: string) => {
      const p = ownPresets(kind).find(x => x.id === id);
      if (!p || !window.confirm(t("own.delConfirm", { name: p.label }))) return false;
      removeOwnPreset(kind, p.id);
      return true;
    },
  };
}
