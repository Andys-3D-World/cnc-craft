/**
 * MASCHINENGRENZEN: Prüfung beim Start (nur GRBL-Familie). Gerechnet wird nur in Rust (softlimits.rs, als WebAssembly)
 *
 * Über der Grenze: Start gesperrt, rote Meldung mit Achsen und Betrag. „Trotzdem starten“ gibt es nur bewusst im Fenster,
 * weil die Einstellungen der Steuerung falsch sein können oder eine Firmware ihren Bereich anders legt.
 * Nicht prüfbar (nicht referenziert, $13x fehlt, G92 im Job …): deutliche Warnung, der Start bleibt erlaubt.
 * Antwortet Rust nicht: Start gesperrt – ungeprüft fährt nichts los.
 */
import { t } from "../i18n/i18n";
import { machine, sendAndWait } from "../machine";
import { rotary } from "../rotary";
import { isLathe, isPlasma } from "../machineMode";
import { type LimitOver, type JobExtents, type LimitResult } from "../softLimits";
import { askChoice } from "./unsavedDialog";
import { rustOnly } from "../wasm/rustNow";
import { options } from "../editor/editorState";
import { rustUiNow } from "../rustUi";

let asking = false;

const fmt = (v: number) => v.toFixed(2);

function overText(o: LimitOver): string {
  if (o.kind === "span") return t("lim.span", { axis: o.axis, by: fmt(o.by) });
  return t("lim.over", { axis: o.axis, by: fmt(o.by), dir: o.kind === "+" ? "+" : "−" });
}

/** Für das Einrichteblatt: nur die sicheren Überschreitungen als Text (keine Maschine: nichts) */
/** Schalter „Rust“: beide Prüfungen laufen in Rust (src-ui/startchkw.rs); was sendet ($$), ruft Rust über host.
 *  Ohne Rust: die *Ts-Fassungen. Wirft der Rust-Teil, ist der Start gesperrt. */
const rustHost = (log: (s: string) => void = () => {}) => ({
  t, log, machine, rotary, isLathe, isPlasma, softLimits, sendAndWait, askChoice,
});
export function limitReport(lines: string[]): string[] {
  const ui = options.rust2d ? rustUiNow() : null;
  if (!ui?.limit_report) return limitReportTs(lines);
  try { return ui.limit_report(rustHost(), lines); } catch { return [t("lim.noRust")]; }
}
export async function limitsAllowStart(lines: string[], log: (s: string) => void): Promise<boolean> {
  const ui = options.rust2d ? rustUiNow() : null;
  if (!ui?.limits_allow_start) return limitsAllowStartTs(lines, log);
  try { return (await ui.limits_allow_start(rustHost(log), lines)) === true; } catch { log(`⛔ ${t("lim.noRust")}`); return false; }
}

export function limitReportTs(lines: string[]): string[] {
  if (!machine.connected || machine.protocol !== "grbl") return [];
  let res: LimitResult;
  try { res = evaluate(lines).res; } catch { return [t("lim.noRust")]; }
  return res.over.length ? [t("sheet.limitOver", { list: res.over.map(overText).join(", ") })] : [];
}

/** Eingaben für die Prüfung (Lage, Einstellungen der Steuerung) – ohne die Rechnung */
function inputs() {
  const num = (k: string) => parseFloat(machine.settings.get(k) ?? "");
  const { mpos, wpos } = machine.status;
  const wco = [mpos[0] - wpos[0], mpos[1] - wpos[1], mpos[2] - wpos[2]];
  const start = { wpos, wco, activeWcs: machine.wcs };
  // Referenziert? $22 aus: Zählerstand ohne Bezug. Nach Alarm/$X auch nicht. Sonst ($22 an, kein Alarm seit Verbinden): ja.
  const homed = ((num("$22") | 0) & 1) === 1 && machine.homeState !== "lost";
  const skip = rotary.on && rotary.axis !== "a" && !isPlasma() && !isLathe() ? [rotary.along === "y" ? 0 : 1] : [];
  const env = {
    travel: [num("$130"), num("$131"), num("$132")],
    homeDirMask: num("$23") | 0,
    pulloff: num("$27"),
    homed, mpos, wpos, skip
  };
  return { start, env };
}

/** Prüfung: nur Rust (softlimits.rs, soft_limits als WebAssembly) – nur ein vollständiges Ergebnis gilt, sonst ein Fehler */
function evaluate(lines: string[]): { ext: JobExtents; res: LimitResult } {
  const { start, env } = inputs();
  return softLimits({ text: lines.join("\n"), start, env });
}
function softLimits(args: { text: string; start: unknown; env: unknown }): { ext: JobExtents; res: LimitResult } {
  const list = (v: unknown) => Array.isArray(v) && v.every(x => typeof x === "string");
  return rustOnly<{ ext: JobExtents; res: LimitResult }>("soft_limits", args, "softLimits", (x: unknown) => x,
    (x: any) => !!x?.res && !!x.ext && Array.isArray(x.res.over) && x.res.over.every((o: any) => typeof o?.axis === "string" && Number.isFinite(o.by))
      && Array.isArray(x.res.zLaterOver) && list(x.res.unknownAxes) && list(x.res.noSettings) && typeof x.res.notHomed === "boolean" && list(x.ext.notes));
}

export async function limitsAllowStartTs(lines: string[], log: (s: string) => void): Promise<boolean> {
  if (machine.protocol !== "grbl") return true;
  if (asking) return false;
  if (!machine.settings.has("$130") && machine.status.state === "Idle") {
    try { await sendAndWait("$$", 5000, true); } catch { /* unten: Warnung „Einstellungen fehlen“ */ }
  }
  let ext: JobExtents, res: LimitResult;
  // ungeprüft fährt nichts los: ohne Antwort von Rust ist der Start gesperrt
  try { ({ ext, res } = evaluate(lines)); } catch { log(`⛔ ${t("lim.noRust")}`); return false; }

  if (res.notHomed) log(`⚠ ${t("lim.notHomed")}`);
  if (res.noSettings.length) log(`⚠ ${t("lim.noSettings", { axes: res.noSettings.join(", ") })}`);
  if (res.unknownAxes.length) log(`⚠ ${t("lim.unknownPos", { axes: res.unknownAxes.join(", ") })}`);
  for (const n of ext.notes) log(`⚠ ${t("lim.note." + n)}`);
  if (res.zLaterOver.length) log(`⚠ ${t("lim.zLater", { list: res.zLaterOver.map(overText).join(", ") })}`);
  if (!res.over.length) return true;

  const list = res.over.map(overText);
  log(`⛔ ${t("lim.blocked", { list: list.join(", ") })}`);
  asking = true;
  try {
    const choice = await askChoice(t("lim.title"), `${list.join("\n")}\n\n${t("lim.hint")}`, [
      { key: "force", label: t("lim.force") },
      { key: "cancel", label: t("lim.cancel"), primary: true, cancel: true }
    ], true);
    if (choice !== "force") return false;
    log(`⚠ ${t("lim.forced")}`);
    return true;
  } finally { asking = false; }
}
