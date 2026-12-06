/**
 * Kamera-Fenster ↔ Rust: Werte als JSON für src-wasm/camwin.rs / src-ui/camw.rs. JSON kennt NaN und Infinity nicht –
 * sie gehen als {"__n": "NaN"} hinüber, damit Rust sie wie JavaScript liest (Wahrheitswert, Math.max …).
 * null = ließ sich nicht als JSON schreiben (dann bleibt das bisherige Fenster).
 */
export function camWire(v: unknown): string | null {
  try {
    const s = JSON.stringify(v, (_k, x) => (typeof x === "number" && !Number.isFinite(x) ? { __n: String(x) } : x));
    return s === undefined ? "null" : s;
  } catch {
    return null;
  }
}
