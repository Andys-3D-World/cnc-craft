/**
 * X/Y ANTASTEN im Abschnitt „Antasten“ (Reiter „Maschine“, Fräse mit GRBL) – nur noch der Anschluss
 *
 * Abschnitt, Felder und Rückfrage: src-ui/xyprobew.rs. Ein Versuch: src-ui/xyph.rs, die Fahrten: xyprobe.rs. Der Stopp
 * (abortProbe) bleibt hier in TS. Gestartet wird erst nach einer Rückfrage, die sagt, was die Maschine fährt.
 * Steht im Seitenbereich und nicht in einem Fenster: so bleiben die Fahr-Knöpfe erreichbar, mit denen man die Spitze
 * vor jeder Messung selbst hinstellt.
 */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT } from "../machine";
import { guard, step, abortProbe, settled, freshStatus, probeReady } from "../probe";
import { holdSupported } from "../jogRulesRust";
import { rustUiNow } from "../rustUi";
import { panelHtml } from "./panelTpl";

// HTML aus Rust (src-wasm/panels.rs)
export function xyProbeHtml(): string {
  return panelHtml("xyProbe", t);
}

export interface XYHost {
  ready(): boolean;
  run(what: () => Promise<boolean>): Promise<void>;
  busy(): boolean;
  log(s: string): void;
}

/** Gibt refresh zurück. o = Einstellungen des Abschnitts, st = was zwischen den Messungen bleibt (Rust füllt beide) */
export function initXyProbe(h: XYHost): () => void {
  const o = {}, st = { sides: {}, result: "", homeAt: "" };
  const flow = { t, machine, guard, step, settled, freshStatus, probeReady, o };
  return rustUiNow()!.xy_probe_init({
    t, h, machine, MACHINE_EVENT, o, st, holdSupported, abortProbe,
    confirm: (q: string) => window.confirm(q),
    attempt: () => rustUiNow()!.xyp_attempt(flow, st, h.log),
  });
}
