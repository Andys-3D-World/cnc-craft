/**
 * LÄNGEN UND EINHEITEN GEGEN RUST PRÜFEN (src-tauri/src/units.rs)
 *
 * Wenn ein Feld im Zoll-Modus gelesen oder geschrieben wird, rechnet Rust dieselbe Umwandlung nach; das Fenster vergleicht.
 * Benutzt wird weiter das Ergebnis des Fensters. Höchstens ein Vergleich pro Sekunde.
 */
import { checkImport, importInApp } from "./importers/importRust.ts";
import * as U from "./units.ts";

/** Ergebnis eines Aufrufs [Name, Argumente …] wie `units::call` (keine endliche Zahl → Text) */
export function unitsCall(c: unknown[]): unknown {
  const [name, ...a] = c as [string, ...any[]];
  const f = (v: unknown) => (typeof v === "number" && !Number.isFinite(v) ? String(v) : v);
  switch (name) {
    case "parseLen": return f(U.parseLen(a[0], a[1]));
    case "fmtLen": return U.fmtLen(a[0], a[1], a[2]);
    case "fmtLenShort": return U.fmtLenShort(a[0], a[1], a[2]);
    case "fmtDia": return U.fmtDia(a[0], a[1]);
    case "fmtLong": return U.fmtLong(a[0], a[1]);
    case "fmtFeed": return U.fmtFeed(a[0], a[1], a[2]);
    case "mmText": return U.mmText(a[0]);
    case "mmToField": return U.mmToField(a[0], a[1]);
    case "fieldToMm": return U.fieldToMm(a[0], a[1]);
    case "inchStep": return f(U.inchStep(a[0]));
    case "reportsInches": return U.reportsInches(a[0]);
    case "jogStepIndex": return U.jogStepIndex(a[0], a[1]);
    case "convertNumberText": return U.convertNumberText(a[0]);
    default: return null;
  }
}

let last = 0;
/** calls = Aufrufe, want = was das Fenster bekam */
export function checkUnits(calls: unknown[][], want: unknown[]) {
  if (!importInApp()) return;
  const now = Date.now();
  if (now - last < 1000) return;
  last = now;
  try { checkImport("units_check", { calls: JSON.parse(JSON.stringify(calls)) }, JSON.parse(JSON.stringify(want.map((v, i) => (calls[i][0] === "parseLen" || calls[i][0] === "inchStep") && typeof v === "number" && !Number.isFinite(v) ? String(v) : v)))); } catch { /* egal */ }
}
