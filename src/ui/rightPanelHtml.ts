/**
 * GERÜST DER RECHTEN SEITE (Job-Leiste, drei Reiter, Konsole) als HTML – für ui/rightPanel.ts, ohne Fenster, damit es
 * auch in Tests läuft. Gebaut nur in Rust (src-wasm/rightpanel.rs, Befehl right_panel). Das Rechen-Modul ist beim Aufbau
 * schon geladen (main.ts wartet darauf; ohne es gibt es nur die rote Meldung mit Stopp-Knopf), die Leiste samt
 * Stopp-Knopf steht also sofort. Die Teile darin (Spindel, Antasten, Laser-Ebenen …) kommen fertig als s.<name>.
 */
import { rustOnly } from "../wasm/rustNow.ts";

/** Namen der eingesetzten Teile (fertiges HTML oder Zahl als Text) */
export const RP_SLOTS = ["modeSwitch", "laserLayers", "plasmaCuts", "lathePanel", "plotterPen", "toolPicker", "opsPanel", "millProfilePicker", "troW", "troWMin", "troWMax", "troStep", "troStepMin", "troStepMax", "fluteIn", "fluteStart", "fluteOut", "fluteEnd", "skinDefault", "skinMin", "skinMax", "skinFeedMin", "plotterSettings", "postRows", "toolSummary", "stockSection", "placesSection", "twoSidedSection", "laserSettings", "rotarySection", "plasmaSettings", "machineLine", "pinLeds", "wcsRow", "latheZero", "iconJobHere", "macroPanel", "spindlePanel", "vfdPanel", "probePanel", "workshopPanel", "gamepadPanel", "iconConsole"] as const;
export type RpSlots = Record<(typeof RP_SLOTS)[number], string>;
/** Übersetzung eines Schlüssels (t aus i18n.ts) */
export type Tr = (key: string) => string;

let keys: string[] | null = null;

export function rightPanelHtml(tr: Tr, s: RpSlots): string {
  // Rust nennt die Schlüssel, die es braucht (einmal), dann bekommt es deren Texte
  keys ??= rustOnly<string[]>("right_panel", { keys: true }, "right panel", (r: any) => r?.keys, Array.isArray);
  const tx = Object.fromEntries(keys.map(k => [k, tr(k)]));
  return rustOnly<string>("right_panel", { tx, s }, "right panel", (r: any) => r?.html,
    (x: unknown) => typeof x === "string" && x.includes('id="btn-job-stop"'));
}
