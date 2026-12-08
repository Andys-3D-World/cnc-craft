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
import type { TItem } from "./toolForm";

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
export const checkCss = "display:flex;gap:6px;align-items:center;font-size:0.85rem;";

/** Rahmen, Tasten und `panel` baut src-ui/toolpanelh.rs */
export function openToolPanel(o: ToolPanelOptions): ToolPanel {
  return rustUiNow()!.tool_panel_open({ icon, t, clearLivePreview }, o);
}
