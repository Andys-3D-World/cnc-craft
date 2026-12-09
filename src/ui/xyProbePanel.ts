/**
 * X/Y ANTASTEN im Abschnitt „Antasten“ (Reiter „Maschine“, Fräse mit GRBL) – Fahrten in xyProbe.ts
 *
 * Ein Versuch (Messung aufzeichnen und von Rust nachrechnen lassen, Nullpunkt setzen, Ergebnis-Zeile) läuft in
 * src-ui/xyph.rs; die Fahrten selbst, settled/step und der Stopp (abortProbe) bleiben hier in TS und werden nur gerufen.
 *
 * Steht im Seitenbereich und nicht in einem Fenster: so bleiben die Fahr-Knöpfe erreichbar, mit denen man die Spitze
 * vor jeder Messung selbst hinstellt. Gestartet wird erst nach einer Rückfrage, die sagt, was die Maschine fährt.
 */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT } from "../machine";
import { guard, step, xyIO, abortProbe, settled, freshStatus } from "../probe";
import { holdSupported } from "../jogRulesRust";
import {
  cleanXY, Corner, probeEdge, probeHole, probeInnerCorner, probeOuterCorner, Sides, SIDE_OF, XYDir, XYFail, XYOpts,
} from "../xyProbe";
import { recordXY } from "../xyProbeRec";
import { checkImport, importInApp } from "../importers/importRust";
import { checkAfterNow, rustOnly } from "../wasm/rustNow";
import { rustUiNow } from "../rustUi";
import { panelHtml, XYP_KINDS, type XypKind } from "./panelTpl";

const KEY = "cnc_craft_xyprobe";
type Kind = XypKind;
const KINDS: Kind[] = XYP_KINDS;

const o: XYOpts & { kind: Kind; corner: Corner; dir: XYDir; vx: number; vy: number } = { ...cleanXY({}), kind: "outer", corner: { cx: -1, cy: -1 }, dir: "xp", vx: 0, vy: 0 };
try {
  const s = JSON.parse(localStorage.getItem(KEY) || "{}");
  Object.assign(o, rustOnly("xy_probe_check", { job: { kind: "clean", o: s ?? null } }, "cleanXY"));
  if (KINDS.includes(s.kind)) o.kind = s.kind;
  for (const k of ["vx", "vy"] as const) if (Number.isFinite(s[k]) && Math.abs(s[k]) < 10000) o[k] = s[k];
} catch { /* Standard */ }
// Ecke und Richtung werden nicht gemerkt: nach dem Start immer vorne links
const save = () => { try { localStorage.setItem(KEY, JSON.stringify({ tip: o.tip, side: o.side, search: o.search, along: o.along, kind: o.kind, vx: o.vx, vy: o.vy })); } catch { /* egal */ } };

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function xyProbeHtml(): string {
  return panelHtml("xyProbe", t);
}

export interface XYHost {
  ready(): boolean;
  run(what: () => Promise<boolean>): Promise<void>;
  busy(): boolean;
  log(s: string): void;
}

/** Was zwischen den Messungen bleibt: gemessene Seiten, Ergebnis-Zeile, Referenzfahrt beim Messen */
interface XyState { sides: Sides; result: string; homeAt: string }

/**
 * src-ui/xyprobew.rs verbindet den Abschnitt (Art, Ecke/Seite, Felder, Rückfrage, Knöpfe, Skizze); den Versuch
 * fährt src-ui/xyph.rs, der Stopp (abortProbe) bleibt hier. Gibt refresh zurück.
 */
export function initXyProbe(h: XYHost): () => void {
  const st: XyState = { sides: {}, result: "", homeAt: "" };
  return rustUiNow()!.xy_probe_init({
    t, h, machine, MACHINE_EVENT, o, st, save, cleanXY, holdSupported, abortProbe, SIDE_OF, kinds: KINDS,
    confirm: (q: string) => window.confirm(q),
    attempt: () => rustUiNow()!.xyp_attempt(XH, st, h.log),
  });
}

// was der Ablauf in Rust (src-ui/xyph.rs) braucht
const XH = {
  t, machine, guard, step, xyIO, settled, freshStatus, probeEdge, probeHole, probeInnerCorner, probeOuterCorner, SIDE_OF, XYFail,
  recordXY, checkAfterNow, importInApp, checkImport, rustOnly, o,
};
