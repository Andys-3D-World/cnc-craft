/**
 * WERKZEUG-BIBLIOTHEKEN AUS FUSION 360 EINLESEN (.tools / .json)
 *
 * Viele Werkzeug-Händler bieten ihre Fräser als Fusion-360-Bibliothek zum Herunterladen an.
 * Das Format ist offen lesbar: „.tools“ ist eine ZIP-Datei mit einer „tools.json“, „.json“ ist dieselbe Liste
 * ohne ZIP. Darin: { "data": [ { "type": "flat end mill", "unit": "millimeters", "description": …,
 *   "geometry": { DC, SFDM, LCF, OAL, NOF, RE, TA, SIG, TP, NT, "shoulder-length", "thread-profile-angle" … },
 *   "shaft": { "segments": [ { "lower-diameter" … } ] }, "start-values": { "presets": [ { name, n, v_f … } ] } } ] }
 * Übernommen werden Art, Maße, Schneiden, Steigung und die Schnittwerte – die zum eingestellten Material passen,
 * sonst die ersten; alle Vorlagen landen zusätzlich in der Notiz. Halter, Taster, Gewindebohrer & Co. werden
 * übersprungen. Alle Werte prüft danach toolLibrary.sanitize wie bei jedem Import.
 * (Fusion 360 ist eine Marke von Autodesk; CNC Craft liest nur das Dateiformat.)
 */
import { rustNow } from "./wasm/rustNow.ts";
import { inflateLimited } from "./importers/inflateLimit.ts";

/** Liste lesen – nur in Rust (fusiontools.rs, sofort als WebAssembly; in der App fusionToolsRust.ts über die Brücke) */
function fusionNow(data: unknown, material: string): { isLibrary: boolean; tools: any[]; skipped: number } {
  let job: unknown;
  try { job = JSON.parse(JSON.stringify({ data: data ?? null, material })); } catch { return { isLibrary: false, tools: [], skipped: 0 }; }
  const r = rustNow<{ isLibrary: boolean; tools: any[]; skipped: number }>("fusion_tools_check", { job });
  if (!r || !Array.isArray(r.tools)) throw new Error("fusion_tools_check: Rust (WebAssembly) is not available");
  return r;
}

export interface FusionImport {
  tools: any[];      // Rohdaten im Format von MillingTool (noch nicht geprüft)
  skipped: number;   // Einträge, die keine passende Werkzeugart haben (Halter, Taster …)
}

/** Sieht der Inhalt nach einer Fusion-Bibliothek aus? */
export const isFusionLibrary = (data: any): boolean => fusionNow(data, "softwood").isLibrary;

/** Fusion-Liste -> Werkzeuge. material = eingestelltes Material (für die passenden Schnittwerte) */
export function fusionToTools(data: any, material = "softwood"): FusionImport {
  const r = fusionNow(data, material);
  return { tools: r.tools, skipped: r.skipped } as FusionImport;
}

/**
 * Erste .json-Datei aus einer ZIP-Datei (.tools) als Text. Liest das Inhaltsverzeichnis am Dateiende,
 * entpackt mit dem eingebauten DecompressionStream („deflate-raw“). Wirft Error("lib-invalid").
 */
export async function unzipJson(bytes: Uint8Array): Promise<string> {
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const u16 = (o: number) => dv.getUint16(o, true), u32 = (o: number) => dv.getUint32(o, true);
  let eocd = -1;
  for (let i = bytes.length - 22; i >= Math.max(0, bytes.length - 65557); i--) if (u32(i) === 0x06054b50) { eocd = i; break; }
  if (eocd < 0) throw new Error("lib-invalid");
  let p = u32(eocd + 16);
  const count = u16(eocd + 10);
  for (let e = 0; e < count && p + 46 <= bytes.length; e++) {
    if (u32(p) !== 0x02014b50) break;
    const method = u16(p + 10), size = u32(p + 20), nameLen = u16(p + 28), extraLen = u16(p + 30), commLen = u16(p + 32);
    const local = u32(p + 42);
    const name = new TextDecoder().decode(bytes.subarray(p + 46, p + 46 + nameLen));
    p += 46 + nameLen + extraLen + commLen;
    if (!/\.json$/i.test(name) || u32(local) !== 0x04034b50) continue;
    const start = local + 30 + u16(local + 26) + u16(local + 28);
    const raw = bytes.subarray(start, start + size);
    if (method === 0) return new TextDecoder().decode(raw);
    if (method !== 8 || typeof DecompressionStream === "undefined") throw new Error("lib-invalid");
    // Obergrenze beim Entpacken: eine winzige präparierte Datei darf den Speicher nicht füllen
    const out = await inflateLimited(raw, "deflate-raw").catch(() => { throw new Error("lib-invalid"); });
    return new TextDecoder().decode(out);
  }
  throw new Error("lib-invalid");
}
