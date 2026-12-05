/**
 * REFERENZFAHRT BEIM VERBINDEN – die Entscheidung ohne Oberfläche (Tests: `npm test`)
 *
 * Mit dem Haken „Beim Verbinden Referenzfahrt“ fährt die Maschine nie mehr einfach los (Issue #15):
 *  - nur bei einer echten neuen Verbindung, nicht wenn zwischen verbundenen Maschinen gewechselt wird
 *  - erst nach einer Rückfrage im Fenster; danach wird alles noch einmal geprüft (gleiche Maschine, steht still)
 */

export interface AutoHomeContext {
  wanted: boolean;     // Haken gesetzt
  switched: boolean;   // das „verbunden“ kam nur vom Wechsel zu einer schon verbundenen Maschine
  grbl: boolean;       // GRBL-Familie (nicht Marlin, Ruida, K40)
  connected: boolean;
  setting22: string | undefined; // $22 – "0" = Referenzfahrt am Board ausgeschaltet
  state: string;       // Idle, Alarm, Run …
  jobActive: boolean;
}

/** skip = nichts tun, off22 / busy = nur Meldung, ask = nachfragen (bzw. nach der Rückfrage: jetzt schicken) */
export type AutoHomeStep = "skip" | "off22" | "busy" | "ask";

export function autoHomeStep(c: AutoHomeContext): AutoHomeStep {
  if (!c.wanted || c.switched || !c.grbl || !c.connected) return "skip";
  if (c.setting22 === "0") return "off22";
  const s = (c.state || "").split(":")[0];
  if (c.jobActive || (s && s !== "Idle" && s !== "Alarm")) return "busy";
  return "ask";
}
