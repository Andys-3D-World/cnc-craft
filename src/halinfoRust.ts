/**
 * grblHAL-EINSTELLUNGEN IN RUST (src-tauri/src/halinfo.rs, im Fenster als WebAssembly)
 *
 * Beim Abfragen der Einstellungs-Beschreibungen ($EG, $ES, $ESG) merkt sich grblhalInfo.ts jede Zeile (und blendet sie
 * gleich beim Eintreffen in der Konsole aus). Danach liest Rust dieselben Zeilen; seine Einstellungen und Gruppen gelten,
 * wenn die Antwort vollständig ist und Rust dieselben Zeilen als Einstellungs-Zeilen erkannt hat wie das Fenster.
 * Sonst bleibt, was das Fenster gelesen hat. Ohne WebAssembly vergleicht Rust in der App später (nur Konsole).
 */
import { checkImport, importInApp } from "./importers/importRust.ts";
import { hal, type HalSetting } from "./grblhalInfo.ts";
import { rustNow } from "./wasm/rustNow.ts";

/** Stand nach dem Lesen (wie `halinfo::run`) */
export function halSummary(handled: boolean[]) {
  return JSON.parse(JSON.stringify({ settings: [...hal.settings.values()], groups: [...hal.groups.entries()], handled }));
}

const str = (v: unknown) => typeof v === "string";
const int = (v: unknown) => Number.isInteger(v);
/** eine Einstellung so, wie grblhalInfo.ts sie ablegt */
function settingOk(s: any): s is HalSetting {
  return !!s && int(s.id) && int(s.group) && str(s.name) && str(s.unit) && typeof s.type === "number" && Number.isFinite(s.type)
    && Array.isArray(s.labels) && s.labels.every(str) && str(s.min) && str(s.max) && typeof s.reboot === "boolean" && str(s.desc);
}

/** Rust liest die Zeilen; true = seine Einstellungen gelten jetzt (hal), false = die des Fensters bleiben */
export function halInfoNow(rec: [string, boolean][] | null): boolean {
  if (!rec) return false;
  const lines = rec.map(r => r[0]), handled = rec.map(r => r[1]);
  const r = rustNow<any>("hal_info_check", { job: { lines } });
  if (r === null) {
    if (importInApp()) checkImport("hal_info_check", { job: { lines } }, halSummary(handled));
    return false;
  }
  const ok = r && Array.isArray(r.settings) && r.settings.every(settingOk) && Array.isArray(r.groups)
    && r.groups.every((g: any) => Array.isArray(g) && g.length === 2 && int(g[0]) && str(g[1]))
    && Array.isArray(r.handled) && r.handled.length === handled.length && r.handled.every((h: unknown, i: number) => h === handled[i])
    && new Set(r.settings.map((s: HalSetting) => s.id)).size === r.settings.length;
  if (!ok) { console.warn("hal_info_check: Rust (WebAssembly) answer not usable, the window's reading stays", r); return false; }
  hal.settings.clear();
  for (const s of r.settings as HalSetting[]) hal.settings.set(s.id, s);
  hal.groups.clear();
  for (const [k, v] of r.groups as [number, string][]) hal.groups.set(k, v);
  return true;
}
