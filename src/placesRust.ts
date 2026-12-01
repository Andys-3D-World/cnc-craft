/**
 * SPANNPLÄTZE NUR IN RUST (src-tauri/src/places.rs, im Fenster als WebAssembly)
 *
 * Liste säubern, Ecken, Nullpunkt, G10-Befehl, Abweichung, Backen und der Grund, warum der Nullpunkt gesperrt ist,
 * rechnet nur Rust. Ohne brauchbare Antwort: der Nullpunkt bleibt gesperrt ("noRust"), gezeichnet wird nichts.
 */
import type { Place, Rect, XY, Corner, ZeroBlock } from "./places.ts";
import { rustNow, rustOnly } from "./wasm/rustNow.ts";

export interface BlockIn { connected: boolean; grbl: boolean; rotary: boolean; back: boolean; locked: boolean; homed: boolean; inches: boolean }
export type Jaws = { fixed: Rect; moving: Rect } | null;
export interface PlaceCalc {
  corners: XY[]; zero: XY; back: XY[]; command: string; offset: { ok: boolean; dx: number; dy: number }; jaws: Jaws; blocked: ZeroBlock;
}

const isXY = (p: any) => !!p && Number.isFinite(p.x) && Number.isFinite(p.y);
const isRect = (r: any) => isXY(r) && Number.isFinite(r.w) && Number.isFinite(r.h);
const jawsOk = (j: any) => j === null || (!!j && isRect(j.fixed) && isRect(j.moving));
const job = (j: object) => JSON.parse(JSON.stringify(j));

/** Liste sauber machen (nur Rust) */
export function cleanNow(raw: unknown): Place[] {
  return rustOnly("places_check", { job: { op: "clean", raw: JSON.parse(JSON.stringify(raw ?? null)) } }, "cleanPlaces", (r: unknown) => r, Array.isArray);
}

/** Alles für den gewählten Platz auf einmal (Ecken, Nullpunkt, G10-Befehl, Abweichung, Backen, Sperrgrund) – nur Rust */
export function placesNow(place: Place, stock: Rect, current: XY, mpos: XY, block: BlockIn): PlaceCalc {
  return rustOnly("places_check", { job: job({ op: "calc", place, stock, current, mpos, block }) }, "places");
}

/** Zum Zeichnen: feste Ecke, Nullpunkt und Backen. null = keine Antwort von Rust (dann wird nichts gezeichnet) */
export function placeView(place: Place, stock: Rect): { corner: XY; zero: XY; jaws: Jaws } | null {
  const r = rustNow<any>("places_check", { job: job({ op: "view", place, stock }) });
  return r && isXY(r.corner) && isXY(r.zero) && jawsOk(r.jaws) ? r : null;
}

const WHY = ["connect", "grbl", "rotary", "back", "busy", "home", "inch", ""];
/** Darf der Nullpunkt gesetzt werden? Ohne gültige Antwort von Rust: nein ("noRust") */
export function zeroBlockedNow(block: BlockIn): ZeroBlock {
  const r = rustNow<string>("places_check", { job: { op: "blocked", block: { ...block } } });
  return typeof r === "string" && WHY.includes(r) ? (r as ZeroBlock) : "noRust";
}

/** Aus einem schon gesetzten Nullpunkt die Stelle einer Ecke. null = keine Antwort von Rust */
export function fromZeroNow(zero: XY, stock: Rect, corner: Corner): XY | null {
  const r = rustNow<XY>("places_check", { job: job({ op: "fromZero", zero, stock, corner }) });
  return isXY(r) ? r : null;
}
