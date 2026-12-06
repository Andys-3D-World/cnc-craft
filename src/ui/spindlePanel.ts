/**
 * SPINDEL / LASER / BRENNER (Reiter "Maschine")
 *
 * Wie die Handsteuerung in Estlcam – je nach Betriebsart:
 *   Fräse  – Spindel an/aus, Drehrichtung (M3 rechts / M4 links), Drehzahl (S)
 *   Laser  – Testschuss zum Ausrichten/Fokussieren: nur solange gedrückt, mit Zeitgrenze
 *   Plasma – Höhenregelung (THC) von Hand frei-/sperren,
 *            Pilotzündung testen (ein Klick: Brenner kurz in der Luft zünden, 0,2–2 s),
 *            Brenner-Test (gedrückt halten, höchstens 3 s)
 * Darunter für alle: Overrides als Schieberegler 10–200 % (Vorschub, Spindel bzw.
 * Laserleistung) und Eilgang 25/50/100 %. Overrides wirken sofort, auch mitten im Job.
 *
 * GRBL kennt für Overrides nur die Echtzeit-Bytes 100 %, ±10 %, ±1 % – setOverride()
 * rechnet die kürzeste Folge aus (machine.ts). Unter 10 % geht nicht: "aus" ist M5.
 * Während ein Job pausiert ist, schaltet "aus/an" die Spindel mit dem Spindel-Stopp-
 * Override (0x9E) – GRBL fährt sie beim Fortsetzen von selbst wieder hoch.
 */
import { laserFire } from "../laserFire";
import { latheSettings } from "../lathe/latheJob";
import { isLathe } from "../machineMode";
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT, RT, OV_MIN, OV_MAX, send, realtime, setOverride, canCommand } from "../machine";
import { currentMachine } from "./machineWizard";
import { plasmaSettings } from "../plasmaCuts";
import { spindleCode, spindleInverted, setSpindleInverted } from "../spindleDir";
import { panelHtml } from "./panelTpl";
import { loadRustUi } from "../rustUi";

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function spindlePanelHtml(): string {
  return panelHtml("spindlePanel", t, { ovMin: String(OV_MIN), ovMax: String(OV_MAX) });
}

/** Höchster S-Wert: $30 vom Board, sonst aus der gewählten Maschine, sonst 1000 */
export function maxSpindle(): number {
  const v = boardMaxSpindle();
  return isLathe() ? Math.min(v, latheSettings.job.maxRpm) : v; // Drehbank: nie schneller als für das Futter eingestellt
}
function boardMaxSpindle(): number {
  const s30 = parseFloat(machine.settings.get("$30") || "");
  if (s30 > 0) return s30;
  const m = currentMachine();
  if (m && m.sMax > 0) return m.sMax;
  return 1000;
}

/** Befehle, um die THC von Hand frei-/zu sperren (null = keine THC eingestellt) */
export function thcLines(on: boolean): string | null {
  if (plasmaSettings.thc === "external") return on ? plasmaSettings.thcOut : "M9";
  if (plasmaSettings.thc === "grblhal") return on ? "M65 P2" : "M64 P2";
  return null;
}

/** Befehle nacheinander (Klick-Reihenfolge bleibt erhalten, auch beim schnellen Loslassen) */
function makeQueue(log: (s: string) => void): (lines: string[]) => Promise<void> {
  let chain: Promise<void> = Promise.resolve();
  return (lines: string[]) => {
    chain = chain.catch(() => {}).then(async () => {
      for (const l of lines) await send(l);
    }).catch(e => log(`${t("log.error")} ${e}`));
    return chain;
  };
}

/**
 * src-ui/spindlew.rs verbindet den Bereich (Anzeige, Prüfen, Halten zum Feuern); gesendet wird
 * nur hier (queue, realtime, setOverride). fireGuard: zweite Zeitgrenze beim Feuern – schickt M5, falls der Rust-Teil
 * nicht mehr antwortet (sonst nimmt er sie mit fireUnguard beim Ausschalten weg).
 */
export function initSpindlePanel(log: (s: string) => void) {
  void loadRustUi().then(ui => {
    const queue = makeQueue(log);
    let guard = 0;
    ui!.spindle_init({
      t, log, machine, RT, MACHINE_EVENT, plasmaSettings, latheSettings, isLathe, canCommand, maxSpindle, thcLines,
      spindleCode, spindleInverted, setSpindleInverted, laserFire, realtime, setOverride, queue,
      confirm: (s: string) => window.confirm(s),
      fireGuard: (ms: number) => { clearTimeout(guard); guard = window.setTimeout(() => { guard = 0; if (machine.connected) void queue(["M5"]); }, ms + 250); },
      fireUnguard: () => { clearTimeout(guard); guard = 0; },
    });
  });
}
