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
import { type JobExtents, type LimitResult } from "../softLimits";
import { askChoice } from "./unsavedDialog";
import { rustOnly } from "../wasm/rustNow";
import { rustUiNow } from "../rustUi";

/** Beide Prüfungen laufen in Rust (src-ui/startchkw.rs); was sendet ($$), ruft Rust über host.
 *  Wirft der Rust-Teil (oder fehlt er), ist der Start gesperrt. */
const rustHost = (log: (s: string) => void = () => {}) => ({
  t, log, machine, rotary, isLathe, isPlasma, softLimits, sendAndWait, askChoice,
});
/** Für das Einrichteblatt: nur die sicheren Überschreitungen als Text (keine Maschine: nichts) */
export function limitReport(lines: string[]): string[] {
  try { return rustUiNow()!.limit_report(rustHost(), lines); } catch { return [t("lim.noRust")]; }
}
export async function limitsAllowStart(lines: string[], log: (s: string) => void): Promise<boolean> {
  try { return (await rustUiNow()!.limits_allow_start(rustHost(log), lines)) === true; } catch { log(`⛔ ${t("lim.noRust")}`); return false; }
}

/** Prüfung: nur Rust (softlimits.rs, soft_limits als WebAssembly) – nur ein vollständiges Ergebnis gilt, sonst ein Fehler */
function softLimits(args: { text: string; start: unknown; env: unknown }): { ext: JobExtents; res: LimitResult } {
  const list = (v: unknown) => Array.isArray(v) && v.every(x => typeof x === "string");
  return rustOnly<{ ext: JobExtents; res: LimitResult }>("soft_limits", args, "softLimits", (x: unknown) => x,
    (x: any) => !!x?.res && !!x.ext && Array.isArray(x.res.over) && x.res.over.every((o: any) => typeof o?.axis === "string" && Number.isFinite(o.by))
      && Array.isArray(x.res.zLaterOver) && list(x.res.unknownAxes) && list(x.res.noSettings) && typeof x.res.notHomed === "boolean" && list(x.ext.notes));
}
