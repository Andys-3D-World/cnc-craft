/**
 * FENSTER MIT FELDERN LINKS UND BILD RECHTS (Zier-Fräsen, Foto mit dem V-Stichel): Rahmen, Felder und Knöpfe.
 * Das Fenster zeichnet Rust (src-ui/formwin.rs). Rechnen, Bild, Einfügen, Laden und Speichern machen die Fenster selbst.
 */
import { t } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";

/** Felder des Formulars (Texte schon übersetzt); row = Kennung der Zeile (leer: keine) */
export type Field =
  | { k: "num"; id: string; label: string; unit: string; step: string; tip: string; row: string }
  | { k: "sel"; id: string; label: string; opts: [string, string][]; row: string; style: string }
  | { k: "check"; id: string; label: string; row: string; tip: string }
  | { k: "hint"; text: string }
  | { k: "btn"; id: string; cls: string; text: string };

/** Rahmen: Kennung, Breite, Überschrift (sub: Zusatz in grau, z. B. der Dateiname), Einleitung, Hinweis- und Warnzeile, Bild, Knöpfe */
export interface FrameSpec {
  ov: string;
  width: string;
  head: string;
  sub?: string;
  intro?: string;
  form: Field[];
  info: { id: string; style: string };
  warn: { id: string; style: string };
  canvas: { id: string; w?: number; h?: number; style: string };
  buttons: Field[];
  close: { id: string; text: string };
}

/** Was das Fenster anzeigt – Meldungen an Rust */
export interface Frame {
  alive(): boolean;
  canvas(): HTMLCanvasElement;
  text(id: string, s: string): void;
  off(id: string, b: boolean): void;
  show(id: string, b: boolean): void;
  /** Felder (ein Feld mit dem Cursor bleibt, wie es ist), Auswahlen, Haken */
  fill(vals: Record<string, string>, sels: Record<string, string>, checks: Record<string, boolean>): void;
  remove(): void;
}
/** Eingaben aus dem Fenster */
export type Ev = { input(id: string, v: string): void; change(id: string): void; select(id: string, v: string): void; check(id: string, on: boolean): void; click(id: string): void; close(): void };

/** Fenster öffnen – von Rust gezeichnet */
export async function openFrame(spec: FrameSpec, ev: Ev): Promise<Frame> {
  document.getElementById(spec.ov)?.remove();
  return frameRust(await loadRustUi(), spec, ev);
}

/** Rust zeichnet Rahmen und Felder, meldet Eingaben und zeigt, was zurückkommt */
function frameRust(ui: any, spec: FrameSpec, ev: Ev): Frame {
  let cb: ((json: string) => void) | null = null, open = true;
  const tell = (m: object) => cb?.(JSON.stringify(m));
  ui.open_form_win(JSON.stringify(spec), {
    bind: (f: (json: string) => void) => { cb = f; },
    input: ev.input, change: ev.change, select: ev.select, check: ev.check, click: ev.click, close: ev.close,
  });
  return {
    alive: () => open && !!document.getElementById(spec.ov),
    canvas: () => document.getElementById(spec.canvas.id) as HTMLCanvasElement,
    text: (id, s) => tell({ text: [id, s] }),
    off: (id, b) => tell({ off: [id, b] }),
    show: (id, b) => tell({ show: [id, b] }),
    fill: (vals, sels, checks) => tell({ fill: { vals, sels, checks } }),
    remove: () => { open = false; ui.close_form_win(); },
  };
}

/** Kurzformen für die Felder (Schlüssel werden hier übersetzt) */
export const fNum = (id: string, label: string, unit = "mm", step = "0.1", tipKey = "", row = ""): Field => ({ k: "num", id, label: t(label), unit, step, tip: tipKey ? t(tipKey) : "", row });
export const fSel = (id: string, label: string, opts: [string, string][], style = "width:170px;", row = ""): Field => ({ k: "sel", id, label: t(label), opts, row, style });
export const fCheck = (id: string, label: string, row = "", tipKey = ""): Field => ({ k: "check", id, label: t(label), row, tip: tipKey ? t(tipKey) : "" });
export const fHint = (key: string): Field => ({ k: "hint", text: t(key) });
export const fBtn = (id: string, cls: string, text: string): Field => ({ k: "btn", id, cls, text });
