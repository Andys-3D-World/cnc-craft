/**
 * WLAN-ZUGANGSDATEN SICHER ANS BOARD SCHICKEN (ohne DOM – lässt sich einzeln prüfen)
 *
 * Das Problem: GRBL liest jedes Zeichen einzeln und fängt einige SOFORT ab, egal wo sie stehen:
 *   !  = Vorschub anhalten     ?  = Statusabfrage     ~  = weiter
 *   Bytes ab 0x80 (Umlaute, ß, € … in UTF-8) = Echtzeit-Befehle (Overrides …)
 * Steht so ein Zeichen im Passwort, kommt es nie an – das Passwort ist dann falsch.
 * ( ) ; können je nach Firmware als Kommentar gelten, Leerzeichen werden teils entfernt.
 *
 * Lösung je Firmware:
 *   FluidNC       – Werte dürfen %HH-kodiert sein (FluidNC dekodiert sie, „uriDecode“):
 *                   problematische Zeichen werden als %21, %3F, %C3%A4 … geschickt
 *   grblHAL       – ! ? ~ gehen, wenn $39=0 (druckbare Echtzeit-Zeichen aus) – kurz umstellen,
 *                   danach den alten Wert zurück. Umlaute: nur über die Weboberfläche
 *   Grbl_ESP32 / MKS DLC32 – kein Ausweg über die Leitung: dann über die Weboberfläche des Boards
 *                   (http://IP/command?plain=…), dort läuft nichts durch den Zeichenfilter
 *   MKS DLC32 MAX (und neuere MKS-Firmware) – kennt [ESP100]/[ESP101] NICHT („Invalid $ statement“),
 *                   dafür eigene Nummern: $50 WLAN-Art (1 = eigenes WLAN, 2 = Heimnetz), $51/$52 eigenes WLAN,
 *                   $53/$54 Heimnetz. Über die Weboberfläche mit [ESP401]P=53 T=S V=… (ohne Zeichenfilter)
 *
 * Gerechnet nur in Rust (src-wasm/wifiplan.rs, Befehl „wifi“); ohne brauchbare Antwort gibt es einen Fehler und es
 * wird nichts geschickt (tests/wifiRust.test.ts, feste Antworten der früheren Rechnung). Das Passwort geht dabei nur in
 * den Rechenkern und zurück – Rust meldet nie einen Wert in einer Fehlermeldung, und dieser Fehler nennt keine Werte.
 */
import { rustOnly } from "./wasm/rustNow.ts";

/** Rust fragen; wirft ohne brauchbare Antwort (die Meldung nennt nur die Art der Rechnung, nie Werte) */
function wifiRust<T>(args: Record<string, unknown>, ok: (r: unknown) => boolean): T {
  return rustOnly<T>("wifi", args, "wifi " + String(args.op), r => r, r => r !== null && r !== undefined && ok(r));
}
const isStr = (v: unknown) => typeof v === "string";
const strList = (v: unknown) => Array.isArray(v) && v.every(isStr);

export type WifiFw = "fluidnc" | "grblhal" | "esp32" | "none";
export type WifiMode = "sta" | "ap";

export interface CharReport {
  realtime: string[];   // ! ? ~
  nonAscii: string[];   // Umlaute, Sonderzeichen außerhalb ASCII
  comment: string[];    // ( ) ;
  space: boolean;
  percent: boolean;
  control: boolean;     // Steuerzeichen (Tab, Zeilenumbruch …) – gehen nirgends
}

export function analyze(s: string): CharReport {
  return wifiRust<CharReport>({ op: "analyze", s: String(s) }, r => {
    const x = r as CharReport;
    return strList(x?.realtime) && strList(x.nonAscii) && strList(x.comment) && [x.space, x.percent, x.control].every(b => typeof b === "boolean");
  });
}

/** FluidNC: Zeichen, die unterwegs verloren gehen, als %HH */
export function fluidEncode(s: string): string {
  return wifiRust<string>({ op: "fluidEncode", s: String(s) }, isStr);
}

/** Umkehrung (zum Prüfen) */
export function fluidDecode(s: string): string {
  const bytes: number[] = [];
  for (let i = 0; i < s.length; i++) {
    if (s[i] === "%" && /^[0-9a-fA-F]{2}$/.test(s.slice(i + 1, i + 3))) { bytes.push(parseInt(s.slice(i + 1, i + 3), 16)); i += 2; }
    else for (const b of new TextEncoder().encode(s[i])) bytes.push(b);
  }
  return new TextDecoder().decode(new Uint8Array(bytes));
}

/** Länge in Bytes (WLAN zählt Bytes, nicht Buchstaben) */
export function byteLen(s: string): number {
  return new TextEncoder().encode(s).length;
}

export interface WifiPlan {
  route: "serial" | "web" | "none";
  lines: string[];        // Befehle in Reihenfolge (über die Leitung oder die Weboberfläche)
  secret: number[];       // Indizes in lines, die das Passwort enthalten (nicht ins Protokoll schreiben)
  restart: string;        // Befehl für den Neustart ("" = von Hand aus-/einschalten)
  notes: string[];        // i18n-Schlüssel mit Hinweisen
  error: string;          // i18n-Schlüssel, warum es nicht geht ("" = geht)
  switchLast?: boolean;   // letzte Zeile schaltet das WLAN sofort um – keine Antwort darauf ist normal
}

export interface WifiPlan {
  route: "serial" | "web" | "none";
  lines: string[];        // Befehle in Reihenfolge (über die Leitung oder die Weboberfläche)
  secret: number[];       // Indizes in lines, die das Passwort enthalten (nicht ins Protokoll schreiben)
  restart: string;        // Befehl für den Neustart ("" = von Hand aus-/einschalten)
  notes: string[];        // i18n-Schlüssel mit Hinweisen
  error: string;          // i18n-Schlüssel, warum es nicht geht ("" = geht)
  switchLast?: boolean;   // letzte Zeile schaltet das WLAN sofort um – keine Antwort darauf ist normal
}

/**
 * Name der Maschine im Netzwerk (Hostname) – damit man mehrere gleiche Boards auseinanderhält.
 * Erlaubt sind nur a–z, 0–9 und „-“ (so verlangt es WLAN/mDNS): „Laser Garage“ -> „laser-garage“
 */
export function hostSlug(name: string): string {
  return wifiRust<string>({ op: "hostSlug", s: String(name) }, isStr);
}

/** Befehl für den Namen je Firmware; halKey: grblHAL-Nummer – ESP32 mit WLAN: $320 (Heimnetz), Ethernet-Boards: $300 */
export function hostLine(fw: WifiFw, host: string, halKey = "$320"): string {
  return wifiRust<string>({ op: "hostLine", fw: String(fw), host: String(host), halHostKey: String(halKey) }, isStr);
}

/** Standard-Namen ab Werk – mehrere Boards heißen dann gleich */
export function isDefaultHost(h: string): boolean {
  return wifiRust<boolean>({ op: "isDefaultHost", s: String(h) }, r => typeof r === "boolean");
}

/**
 * Was wird wie geschickt?
 * canWeb = Weboberfläche des Boards erreichbar (Adresse bekannt)
 * hal39  = aktueller Wert von $39 bei grblHAL (null = unbekannt)
 */
export function planWifi(fw: WifiFw, mode: WifiMode, ssid: string, pw: string, canWeb: boolean, hal39: string | null = null, mks = false, host = "", hal70: string | null = null, halHostKey = "$320"): WifiPlan {
  const sane = [fw, mode, ssid, pw, host, halHostKey].every(isStr) && typeof canWeb === "boolean" && typeof mks === "boolean"
    && (hal39 === null || isStr(hal39)) && (hal70 === null || isStr(hal70));
  if (!sane) throw new Error("wifi plan: unusable values");
  return wifiRust<WifiPlan>({ op: "plan", fw, mode, ssid, pw, canWeb, hal39, mks, host, hal70, halHostKey }, r => {
    const p = r as WifiPlan;
    return isStr(p?.route) && strList(p.lines) && Array.isArray(p.secret) && p.secret.every(n => typeof n === "number") && isStr(p.restart)
      && strList(p.notes) && isStr(p.error) && (p.switchLast === undefined || p.switchLast === true);
  });
}

export interface ApInfo { ssid: string; signal: number; secure: boolean }

/**
 * Antwort auf [ESP410] auswerten: {"AP_LIST":[{"SSID":"…","SIGNAL":"80","IS_PROTECTED":"1"}, …]}
 * (einzeilig oder über mehrere Zeilen verteilt, Zahlen/Wahrheitswerte mit oder ohne Anführungszeichen).
 * Gleiche Namen nur einmal (stärkstes Signal), versteckte Netze (ohne Namen) weg, stärkste zuerst.
 */
export function parseApList(lines: string[]): ApInfo[] {
  // Rust liest die Liste, sortiert wird hier (localeCompare kennt die Sprache, das kann Rust nicht gleich)
  const r = wifiRust<ApInfo[]>({ op: "apList", lines: strList(lines) ? lines : [] }, r => Array.isArray(r)
    && r.every(a => isStr(a?.ssid) && typeof a.signal === "number" && typeof a.secure === "boolean"));
  return r.sort((a, b) => b.signal - a.signal || a.ssid.localeCompare(b.ssid));
}

/** Signal als Balken ▂▄▆█ */
export function signalBars(p: number): string {
  const n = p >= 75 ? 4 : p >= 50 ? 3 : p >= 25 ? 2 : 1;
  return "▂▄▆█".slice(0, n) + "·".repeat(4 - n);
}
