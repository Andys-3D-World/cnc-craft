/**
 * GAMEPAD UND GEDRÜCKT HALTEN IN RUST, MIT DEM TYPESCRIPT GEPRÜFT (src-tauri/src/jogrules.rs)
 *
 * Gefahren wird immer mit den Schritten, die gamepadLogic.ts / holdJogLogic.ts im Fenster planen. Während gefahren wird,
 * geht NICHTS zu Rust: Das Fenster merkt sich höchstens einen Aufruf je Rechnung alle 2 Sekunden (kleine Kopie, sonst
 * nichts) und höchstens 40 Stück. Verglichen wird erst, wenn keiner der Fahr-Teile mehr fährt (busy() = false).
 * Loslassen, Jog-Abbruch (0x85) und Stopp rufen hier nie etwas auf. Rust schickt nichts an die Maschine.
 * Eine Abweichung steht nur in der Konsole. Vorschau im Browser und Tests: nichts wird gemerkt.
 */
import { checkImport, importInApp } from "./importers/importRust";

const MAX = 40, EVERY_MS = 2000, WAIT_MS = 3000;
const buf: [unknown[], unknown][] = [];
const last = new Map<string, number>();
const busyParts = new Set<() => boolean>();
let timer: ReturnType<typeof setTimeout> | null = null;

/** nur endliche Zahlen: NaN/±Unendlich kämen über JSON als null an und wären kein fairer Vergleich */
function finite(v: unknown, depth = 0): boolean {
  if (typeof v === "number") return Number.isFinite(v);
  if (depth > 6 || !v || typeof v !== "object") return true;
  return Object.values(v as Record<string, unknown>).every(x => finite(x, depth + 1));
}

function flush() {
  timer = null;
  for (const b of busyParts) if (b()) { timer = setTimeout(flush, WAIT_MS); return; }
  const pairs = buf.splice(0);
  if (pairs.length) checkImport("jog_rules_check", { calls: pairs.map(p => p[0]) }, pairs.map(p => p[1]));
}

/**
 * Aufruf [Name, Argumente …] und das Ergebnis des Fensters merken (wie in tests/jogRulesRust.test.ts).
 * busy: fährt dieser Teil gerade? Solange irgendein Teil fährt, wartet der Vergleich.
 */
export function noteJog(call: unknown[], result: unknown, busy?: () => boolean) {
  if (!importInApp() || buf.length >= MAX) return;
  if (busy) busyParts.add(busy);
  const name = String(call[0]), now = performance.now();
  if (now - (last.get(name) ?? -Infinity) < EVERY_MS) return;
  last.set(name, now);
  if (!finite(call)) return;
  try { buf.push(JSON.parse(JSON.stringify([call, result === undefined ? null : result]))); } catch { return; }
  if (timer === null) timer = setTimeout(flush, WAIT_MS);
}
