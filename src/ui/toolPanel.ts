/**
 * SCHWEBENDES WERKZEUG-FENSTER
 *
 * Für Werkzeuge mit Live-Vorschau auf der Zeichenfläche: kein abgedunkelter Hintergrund, die Zeichnung bleibt sichtbar.
 * Beim Schließen verschwindet die Vorschau. Den Inhalt zeichnet Rust (src-ui/toolpw.rs) aus `rust` bzw. `items`,
 * Rahmen, Tasten und das Objekt `panel` src-ui/toolpanelh.rs.
 */
import { icon } from "./icons";
import { t } from "../i18n/i18n";
import { clearLivePreview } from "../editor/livePreview";
import { rustUiNow } from "../rustUi";

/** Bausteine eines Fensters, gezeichnet von src-ui/toolform.rs. Texte nur als Text; `icon` ist ein SVG aus icons.ts */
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

export interface ToolPanel {
  el: HTMLElement;
  $: <T extends HTMLElement = HTMLInputElement>(q: string) => T;
  num: (q: string, fallback?: number) => number;
  check: (q: string) => boolean;
  info: (text: string, warn?: boolean) => void;
  close: () => void;
}

export interface ToolPanelOptions {
  id: string;
  ico: string;
  title: string;
  /** früherer Inhalt als HTML – wird nicht mehr benutzt (Rust zeichnet aus `rust` bzw. `items`), bleibt für die Aufrufer */
  body?: string;
  items?: TItem[];
  ok: string;
  onChange: (p: ToolPanel) => void;
  onOk: (p: ToolPanel) => boolean | void | Promise<boolean | void>; // false = Fenster bleibt offen
  onClose?: () => void;
  redraw: () => void;
  /** Inhalt zeichnet Rust (mount_tool_panel in src-ui/toolpw.rs) – welches Fenster und dessen Stand; ohne: Bausteine aus items */
  rust?: { body: string; data: unknown };
}

export const rowCss = "display:flex;justify-content:space-between;align-items:center;gap:10px;font-size:0.85rem;";

/** Rahmen, Tasten und `panel` baut src-ui/toolpanelh.rs */
export function openToolPanel(o: ToolPanelOptions): ToolPanel {
  return rustUiNow()!.tool_panel_open({ icon, t, clearLivePreview }, o);
}
