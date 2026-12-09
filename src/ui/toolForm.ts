/**
 * BAUSTEINE FÜR SCHWEBENDE WERKZEUG-FENSTER (Editor: Anordnen, Perforieren, Vereinfachen …).
 * Ein Fenster beschreibt seinen Inhalt als Liste; Rust zeichnet daraus das Fenster (src-ui/toolform.rs). Das Fenster liest die Felder danach wie gewohnt über ihre Kennungen.
 * Texte kommen nur als Text (maskiert) in die Oberfläche; `icon` ist ein eigenes SVG aus icons.ts.
 */

export type TItem =
  | { k: "hint"; text: string; size?: string }
  | { k: "warnBox"; text: string }
  | { k: "num"; label: string; id: string; value?: string; min?: string; max?: string; step: string; unit?: string; w?: string; cls?: string }
  | { k: "select"; label: string; id: string; w: string; cls?: string; opts: [string, string, boolean?][] }
  | { k: "check"; label: string; id: string; on: boolean; tip?: string; wrap?: "b" | "i" }
  | { k: "btn"; id: string; text: string; cls: string; style?: string; icon?: string }
  | { k: "range"; id: string; min: string; max: string; step: string; value: string }
  | { k: "group"; id?: string; style: string; items: TItem[] }
  | { k: "canvas"; id: string; w: string; h: string; style: string }
  | { k: "mark"; n: number; title: string; sub?: string; step: string; read: string }
  | { k: "textarea"; id: string; rows: string; style: string; ph: string; value: string }
  | { k: "font"; label: string; id: string };
