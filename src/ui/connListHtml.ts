/**
 * LISTEN BEIM VERBINDEN – ohne Fenster, damit es auch in Tests läuft:
 * 📡-Suche (gefundene Geräte), Port-Auswahl (USB/seriell, K40) und die Maschinen-Plätze mit „Alle stoppen“.
 * Gebaut in Rust (src-wasm/connlist.rs) – samt Beschriftung: Gerätename, Telnet/MKS/xTool, Doppel-Hinweis, welche
 * Maschine schon verbunden ist, Zeile unter jeder Maschine, Fortschritt in %. Werte, die JSON nicht tragen kann, werden
 * vorher bereinigt. Antwortet Rust nicht, gibt es nur eine schlichte Notfassung. NUR DIE LISTEN: Suchen, Verbinden,
 * Auswählen und Stoppen bleiben in connection.ts.
 * SICHERHEIT: Sind zwei oder mehr Maschinen verbunden, nimmt slotsHtml das Rust-Ergebnis nur mit id="m-stop-all";
 * sonst baut slotsEmergency eine schlichte Liste, in der „Alle stoppen“ nie fehlt.
 * tests/connListRust.test.ts
 */
import { rustNow } from "../wasm/rustNow.ts";

export type Tr = (key: string, params?: Record<string, string | number>) => string;

/** wie esc() in der 📡-Suche (4 Zeichen) */
const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
/** wie escHtml() in connection.ts (5 Zeichen) */
const escHtml = (s: string) => String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
/** Werte so bereinigen, dass JSON sie trägt (Rust lehnt sonst ab) */
const num = (x: unknown) => (typeof x === "number" && Number.isFinite(x) ? x : 0);
const txt = (x: unknown) => (typeof x === "string" ? x : x === undefined || x === null ? "" : String(x));
const opt = (x: unknown) => (x === undefined || x === null ? undefined : txt(x));

/** Texte für Rust: die Vorlagen roh (Rust setzt {n}, {net} selbst ein, wie t() in mm) */
function texts(tr: Tr, keys: string[]): Record<string, string> {
  const o: Record<string, string> = {};
  for (const k of keys) o[k] = tr(k);
  return o;
}
function ask(cmd: string, a: unknown, must: string[]): string | null {
  try {
    const r = rustNow<{ html: string }>(cmd, a);
    if (r && typeof r.html === "string" && must.every(m => r.html.includes(m))) return r.html;
  } catch { /* Notfassung */ }
  console.warn(cmd + ": keine Antwort von Rust – schlichte Notfassung");
  return null;
}

// ---------------------------------------------------------------- 📡-Suche

/** Ein gefundenes Gerät, wie netScan es liefert */
export interface NetDev { ip: string; port: number; kind: string; host?: string; firmware?: string; name?: string }
/** own: eigene Adresse ("" = unbekannt); slots: Maschinen-Plätze (wer ist schon verbunden, an welchem Port) */
export interface NetFindIn { own: string; devs: NetDev[]; slots: { connected: boolean; port: string }[] }
const NET_KEYS = ["net.foundIn", "net.found", "upd.close", "net.none", "net.dupHint", "net.grblUnknown", "net.connectedShort", "net.openPort",
  "net.connectedAs", "net.use", "net.ruida"];

export function netFindHtml(t: Tr, d: NetFindIn): string {
  const x: NetFindIn = {
    own: txt(d.own),
    devs: d.devs.map(v => ({ ip: txt(v.ip), port: num(v.port), kind: txt(v.kind), host: opt(v.host), firmware: opt(v.firmware), name: opt(v.name) })),
    slots: d.slots.map(m => ({ connected: !!m.connected, port: txt(m.port) })),
  };
  return ask("net_find", { ...x, tx: texts(t, NET_KEYS) }, ['class="net-find-x"'])
    ?? `<div class="net-find-head"><span></span><button class="net-find-x" data-tip="${esc(t("upd.close"))}">✕</button></div><div class="net-find-none">${esc(t("net.none"))}</div>`;
}

// ---------------------------------------------------------------- Port-Auswahl

/** K40 (USB-Gerät, kein serieller Port): n gefundene Boards; Texte roh wie bisher */
export function k40OptsHtml(t: Tr, n: number): string {
  const k = Number.isInteger(n) && n >= 0 && n <= 1000 ? n : 0;
  return ask("k40_opts", { n: k, usb: t("m.k40Usb"), notFound: t("m.k40NotFound") }, ['value="k40:0"'])
    ?? `<option value="k40:0">🔌 ${escHtml(t("m.k40Usb"))}</option>`;
}

/** Ein serieller Port, wie listPorts ihn liefert. Namen kommen vom USB-Gerät selbst – werden maskiert */
export interface PortInfoIn { name: string; chip?: string; product?: string }
export interface PortsIn { ruida: boolean; net: boolean; netVal: string; ports: PortInfoIn[] }
const HINT_KEYS = ["m.hint.ch340", "m.hint.esp32", "m.hint.esp32s3", "m.hint.arduino", "m.hint.stm32", "m.hint.ftdi"];

/** Hinweis zum USB-Chip (Treiber, Board-Art) */
export function chipHint(t: Tr, chip: string | undefined): string {
  switch (chip) {
    case "CH340": case "CH341": return t("m.hint.ch340");
    case "CH9102": case "CH343": case "CP210x": return t("m.hint.esp32");
    case "ESP32-S3/C3 USB": case "ESP32 USB": return t("m.hint.esp32s3");
    case "Arduino": return t("m.hint.arduino");
    case "STM32 USB": return t("m.hint.stm32");
    case "FTDI": return t("m.hint.ftdi");
    default: return "";
  }
}

export function portOptsHtml(t: Tr, d: PortsIn): string {
  const x: PortsIn = { ruida: !!d.ruida, net: !!d.net, netVal: txt(d.netVal), ports: d.ports.map(p => ({ name: txt(p.name), chip: opt(p.chip), product: opt(p.product) })) };
  return ask("port_opts", { ...x, tx: texts(t, ["m.ruidaNet", "m.ruidaUsbNone", "m.noPorts", ...HINT_KEYS]) }, [])
    ?? x.ports.map(p => `<option value="${escHtml(p.name)}">${escHtml(p.name)}</option>`).join("") + (x.net ? `<option value="${escHtml(x.netVal)}">🌐</option>` : "");
}

// ---------------------------------------------------------------- Maschinen-Plätze

/** Farbe des Punkts / der Zustands-Anzeige */
export function slotStateClass(s: string): string {
  if (s === "Idle") return "m-state-idle";
  if (s === "Run" || s === "Jog" || s === "Home") return "m-state-run";
  if (s === "Hold" || s === "Door" || s === "Check" || s === "Sleep") return "m-state-hold";
  if (s === "Alarm") return "m-state-alarm";
  return "m-state-off";
}

/** Ein Platz, wie machineSlots() ihn liefert */
export interface SlotIn {
  id: string; active: boolean; connected: boolean; state: string; mode: string; port: string; firmware: string;
  info: { host?: string; name?: string };
  job: { active: boolean; acked: number; total: number; paused: boolean };
}
/** canAdd: ➕ zeigen (die ausgewählte Maschine ist verbunden) */
export interface SlotsIn { slots: SlotIn[]; canAdd: boolean }

export function slotsHtml(t: Tr, d: SlotsIn): string {
  const x: SlotsIn = {
    canAdd: !!d.canAdd,
    slots: d.slots.map(s => ({
      id: txt(s.id), active: !!s.active, connected: !!s.connected, state: txt(s.state), mode: txt(s.mode), port: txt(s.port), firmware: txt(s.firmware),
      info: { host: opt(s.info?.host), name: opt(s.info?.name) },
      job: { active: !!s.job?.active, acked: num(s.job?.acked), total: num(s.job?.total), paused: !!s.job?.paused },
    })),
  };
  const n = x.slots.filter(s => s.connected).length;
  const must = ['<div class="m-slots-btns">'];
  if (n >= 2) must.push('<button type="button" id="m-stop-all"');
  if (x.canAdd) must.push('id="m-slot-add"');
  const keys = ["ms.title", "ms.selectTip", "ms.notConnected", "ms.machineN", "ms.add", "ms.stopAll", "ms.stopAllTip", ...x.slots.map(s => "mode." + s.mode)];
  const h = ask("m_slots", { ...x, tx: texts(t, keys) }, must);
  // jeder Platz muss da sein (Auswählen geht über data-id), „Alle stoppen“ genau dann, wenn zwei oder mehr verbunden sind
  if (h !== null && h.split('<button type="button" class="m-slot').length - 1 === x.slots.length && h.includes('id="m-stop-all"') === n >= 2) return h;
  return slotsEmergency(t, x, n);
}

/** Notfassung ohne Rust: schlicht, aber jeder Platz wählbar und „Alle stoppen“ fehlt nie (Sicherheit) */
function slotsEmergency(t: Tr, d: SlotsIn, n: number): string {
  const rows = d.slots.map((s, i) => `<button type="button" class="m-slot${s.active ? " active" : ""}" data-id="${escHtml(s.id)}">`
    + `<span class="m-slot-dot ${slotStateClass(s.connected ? s.state || "Idle" : "Offline")}"></span>`
    + `<span class="m-slot-text"><b>${escHtml(t("ms.machineN", { n: i + 1 }))}</b></span></button>`).join("");
  return `<div class="m-slots-title">${escHtml(t("ms.title"))}</div>${rows}<div class="m-slots-btns">`
    + (d.canAdd ? `<button type="button" id="m-slot-add" class="btn-secondary btn-compact">➕ ${escHtml(t("ms.add"))}</button>` : "")
    + (n >= 2 ? `<button type="button" id="m-stop-all" class="btn-secondary btn-compact btn-danger-outline">⛔ ${escHtml(t("ms.stopAll"))}</button>` : "")
    + "</div>";
}
