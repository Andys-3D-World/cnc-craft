/**
 * KLEINE REGELN IN RUST, MIT DEM TYPESCRIPT GEPRÜFT (src-tauri/src/rules.rs)
 *
 * Stopp ohne Job, M3/M4-Tausch, „Auftrag hier starten“, M0/M1 der Simulation, Ähnliches auswählen, Plasma-Zündungen:
 * Das Fenster entscheidet und handelt selbst. ERST DANACH merkt es sich den Aufruf (höchstens einen je Rechnung alle
 * 2 Sekunden, höchstens 40) und lässt Rust ihn später nachrechnen – nie, solange ein Job läuft (busy). Der Stopp-Knopf
 * ruft das erst auf, wenn Feed Hold, Reset oder Jog-Abbruch schon gesendet sind. Rust schickt nichts an die Maschine.
 * Eine Abweichung steht nur in der Konsole. Vorschau im Browser und Tests: nichts wird gemerkt.
 */
import { checkImport, importInApp } from "./importers/importRust";

const MAX = 40, EVERY_MS = 2000, WAIT_MS = 3000;
const buf: [unknown[], unknown][] = [];
const last = new Map<string, number>();
const busyParts = new Set<() => boolean>();
let timer: ReturnType<typeof setTimeout> | null = null;

/** nur endliche Zahlen: NaN/±Unendlich kämen über JSON als null an */
function finite(v: unknown, depth = 0): boolean {
  if (typeof v === "number") return Number.isFinite(v);
  if (depth > 6 || !v || typeof v !== "object") return true;
  return Object.values(v as Record<string, unknown>).every(x => finite(x, depth + 1));
}

function flush() {
  timer = null;
  for (const b of busyParts) if (b()) { timer = setTimeout(flush, WAIT_MS); return; }
  const pairs = buf.splice(0);
  if (pairs.length) checkImport("rules_check", { calls: pairs.map(p => p[0]) }, pairs.map(p => p[1]));
}

/** Aufruf [Name, Argumente …] und das Ergebnis des Fensters merken (wie in tests/rulesRust.test.ts) */
export function noteRule(call: unknown[], result: unknown, busy?: () => boolean) {
  if (!importInApp() || buf.length >= MAX) return;
  if (busy) busyParts.add(busy);
  const name = String(call[0]), now = performance.now();
  if (now - (last.get(name) ?? -Infinity) < EVERY_MS) return;
  last.set(name, now);
  if (!finite(call)) return;
  try { buf.push(JSON.parse(JSON.stringify([call, result === undefined ? null : result]))); } catch { return; }
  if (timer === null) timer = setTimeout(flush, WAIT_MS);
}
