// Tests für „Werkzeug nachmessen bei langen Jobs“ – laufen mit `npm test`. Gerechnet in Rust (place_drift_points in
// millgcode.rs): die Laufzeit schätzt Rust aus dem G-Code selbst, hier über Verweilzeiten (G4 P = Sekunden)
import { test } from "node:test";
import assert from "node:assert/strict";
import { placeDriftPoints, DRIFT_SLOT } from "./camParts.ts";

const M = "M0 (Werkzeug nachmessen)";

test("erste sichere Stelle = Referenz, danach erst nach der eingestellten Zeit", () => {
  // Plätze bei 0, 10, 40, 61, 70, 125 Minuten
  const mins = [0, 10, 40, 61, 70, 125];
  const lines: string[] = [];
  mins.forEach((m, i) => {
    // warten bis zur Minute m, eine winzige Fahrt (die Wartezeit zählt mit der nächsten Fahrt), dann der Platz
    lines.push(`G4 P${(m - (i ? mins[i - 1] : 0)) * 60}`, `G1 X${(i + 1) * 0.001} F6000`, DRIFT_SLOT, `(X${i})`);
  });
  const out = placeDriftPoints(lines.join("\n"), 60, M).split("\n");
  assert.ok(!out.includes(DRIFT_SLOT));
  const at = out.map((l, i) => (l === M ? out[i + 1] : null)).filter(Boolean);
  assert.deepEqual(at, ["(X0)", "(X3)", "(X5)"]); // 0, 61, 125
});

test("ohne Platzhalter bleibt alles gleich", () => {
  const g = "G21\nG0 Z5\nG1 X1 F300";
  assert.equal(placeDriftPoints(g, 30, M), g);
});
