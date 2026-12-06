/**
 * X/Y ANTASTEN im Abschnitt „Antasten“ (Reiter „Maschine“, Fräse mit GRBL) – Ablauf in xyProbe.ts
 *
 * Steht im Seitenbereich und nicht in einem Fenster: so bleiben die Fahr-Knöpfe erreichbar, mit denen man die Spitze
 * vor jeder Messung selbst hinstellt. Gestartet wird erst nach einer Rückfrage, die sagt, was die Maschine fährt.
 */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT } from "../machine";
import { guard, step, xyIO, abortProbe, settled, freshStatus } from "../probe";
import { holdSupported } from "../holdJogLogic";
import {
  cleanXY, Corner, probeEdge, probeHole, probeInnerCorner, probeOuterCorner, Sides, sidesCentre, SIDE_OF, XYDir, XYFail, XYIO, XYOpts,
} from "../xyProbe";
import { recordXY } from "../xyProbeRec";
import { checkImport, importInApp } from "../importers/importRust";
import { checkAfterNow, rustOnly } from "../wasm/rustNow";
import { rustUiNow } from "../rustUi";
import { panelHtml, XYP_KINDS, type XypKind } from "./panelTpl";

/**
 * Antasten mit Aufzeichnung: jeder Aufruf geht unverändert an die Maschine. Danach spielt Rust den Ablauf mit den
 * Antworten nach (xyprobe.rs) und vergleicht Fahrten und Ergebnis – nur Vergleich, Rust fährt nichts. Der Ablauf selbst
 * bleibt im Fenster: er wartet auf jede Antwort der Maschine und muss jederzeit vom Stopp abgebrochen werden können.
 * Rust im Fenster (WebAssembly) rechnet sofort danach nach; ohne WebAssembly in der App später über die Brücke.
 */
function checkRun(args: Record<string, unknown>, want: unknown) {
  if (!checkAfterNow("xy_probe_check", args, want, "xyProbe") && importInApp()) checkImport("xy_probe_check", args, want);
}
async function checked<T>(job: Record<string, unknown>, run: (io: XYIO) => Promise<T>): Promise<T> {
  const rec = recordXY(xyIO);
  try {
    const r = await run(rec.io);
    checkRun({ job, log: rec.log }, { ok: r });
    return r;
  } catch (e) {
    checkRun({ job, log: rec.log }, { err: e instanceof XYFail ? e.code : "error" });
    throw e;
  }
}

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
const n = (v: number, d = 2) => v.toFixed(d);

/** Nullpunkt setzen: gemessen wurde found, die Spitze steht still; Versatz aus der frischen Position */
async function setZero(found: { x?: number; y?: number }, val: { x: number; y: number }): Promise<boolean> {
  if (!await settled()) return false;
  await freshStatus();
  const pos = { x: machine.status.mpos[0], y: machine.status.mpos[1] };
  // Nullpunkt-Befehl: nur Rust (xyprobe). Ohne Antwort ein Fehler – der Ablauf fängt ihn ab, es wird nichts gesendet
  const line = rustOnly<string | null>("xy_probe_check", { job: { kind: "zero", pos, found, val } }, "zeroLine", (r: unknown) => r, (x: unknown) => x === null || typeof x === "string");
  return !!line && await step("G21") && await step(line);
}

/** Der Ablauf, der die Maschine fährt */
async function xyWhat(st: XyState, log: (s: string) => void): Promise<boolean> {
  const val = { x: o.vx, y: o.vy };
  const opts: XYOpts = { tip: o.tip, side: o.side, search: o.search, along: o.along };
  if (o.kind === "outer" || o.kind === "inner") {
    const corner = { ...o.corner }, kind = o.kind;
    const r = await checked({ kind, corner, opts }, io => kind === "outer" ? probeOuterCorner(io, corner, opts) : probeInnerCorner(io, corner, opts));
    if (!await setZero(r, val)) return false;
    st.result = t("xyp.doneCorner", { x: n(o.vx), y: n(o.vy) });
  } else if (o.kind === "hole") {
    const r = await checked({ kind: "hole", opts }, io => probeHole(io, opts));
    if (!await setZero(r, val)) return false;
    st.result = t("xyp.doneHole", { w: n(r.w), h: n(r.h), x: n(o.vx), y: n(o.vy) });
  } else {
    const dir = o.dir;
    const e = await checked({ kind: "edge", dir, opts }, io => probeEdge(io, dir, opts));
    const isX = o.dir[0] === "x";
    if (o.kind === "edge") {
      if (!await setZero(isX ? { x: e } : { y: e }, val)) return false;
      st.result = t("xyp.doneEdge", { axis: isX ? "X" : "Y", v: n(isX ? o.vx : o.vy) });
    } else {
      // neu referenziert: die alten Maschinen-Koordinaten gelten nicht mehr
      if (st.homeAt !== machine.homeState) st.sides = {};
      st.homeAt = machine.homeState;
      st.sides[SIDE_OF[o.dir]] = e;
      const c = rustOnly<ReturnType<typeof sidesCentre>>("xy_probe_check", { job: { kind: "sides", s: { ...st.sides } } }, "sidesCentre", (r: unknown) => r, () => true);
      // sobald zwei gegenüberliegende Seiten da sind, ist diese Achse fertig
      const done = isX ? c.x : c.y;
      if (done !== undefined && !await setZero(isX ? { x: c.x } : { y: c.y }, val)) return false;
      if (done === undefined && (isX ? st.sides.left !== undefined && st.sides.right !== undefined : st.sides.front !== undefined && st.sides.back !== undefined)) {
        delete st.sides[SIDE_OF[o.dir]];
        throw new XYFail("size");
      }
      st.result = done === undefined ? t("xyp.sideOk", { side: t("xyp.side." + SIDE_OF[o.dir]) })
        : t("xyp.doneMid", { axis: isX ? "X" : "Y", w: n((isX ? c.w : c.h)!), v: n(isX ? o.vx : o.vy) });
      // nächste noch fehlende Seite vorschlagen
      const next = (["xp", "xn", "yp", "yn"] as XYDir[]).find(d => st.sides[SIDE_OF[d]] === undefined);
      if (next) o.dir = next;
    }
  }
  log("[X/Y] " + st.result);
  return true;
}

/** Ein Antast-Versuch mit eigenem Wächter; Fehler werden zur Ergebnis-Zeile */
async function xyAttempt(st: XyState, log: (s: string) => void): Promise<boolean> {
  guard.own = true;
  try { return await xyWhat(st, log); }
  catch (e) {
    st.result = e instanceof XYFail ? t("xyp.err." + e.code) : String(e);
    log("[X/Y] " + st.result);
    return false;
  } finally { guard.own = false; }
}

/**
 * src-ui/xyprobew.rs verbindet den Abschnitt (Art, Ecke/Seite, Felder, Rückfrage, Knöpfe, Skizze); der Ablauf,
 * der fährt (xyAttempt), und der Stopp (abortProbe) bleiben hier. Gibt refresh zurück.
 */
export function initXyProbe(h: XYHost): () => void {
  const st: XyState = { sides: {}, result: "", homeAt: "" };
  return rustUiNow()!.xy_probe_init({
    t, h, machine, MACHINE_EVENT, o, st, save, cleanXY, holdSupported, abortProbe, SIDE_OF, kinds: KINDS,
    confirm: (q: string) => window.confirm(q),
    attempt: () => xyAttempt(st, h.log),
  });
}
