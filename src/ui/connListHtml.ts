/**
 * LISTEN BEIM VERBINDEN – ohne Fenster, damit es auch in Tests läuft:
 * 📡-Suche (gefundene Geräte), Port-Auswahl (USB/seriell, K40) und die Maschinen-Plätze mit „Alle stoppen“.
 * Gebaut in Rust (src-wasm/connlist.rs) – samt Beschriftung: Gerätename, Telnet/MKS/xTool, Doppel-Hinweis, welche
 * Maschine schon verbunden ist, Zeile unter jeder Maschine, Fortschritt in %. Die *Ts-Fassungen sind die bisherigen
 * (vorher direkt in src/connection.ts) und springen ein, wenn Rust nicht antwortet, ein Wert nicht passt oder ein
 * wichtiger Knopf fehlt. NUR DIE LISTEN: Suchen, Verbinden, Auswählen und Stoppen bleiben in connection.ts.
 * SICHERHEIT: Sind zwei oder mehr Maschinen verbunden, nimmt slotsHtml das Rust-Ergebnis nur mit id="m-stop-all".
 * tests/connListRust.test.ts
 */
import { rustNow } from "../wasm/rustNow.ts";
import { isDefaultHostTs } from "../wifiCodec.ts";

export type Tr = (key: string, params?: Record<string, string | number>) => string;

/** wie esc() in der 📡-Suche (4 Zeichen) */
const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
/** wie escHtml() in connection.ts (5 Zeichen) */
const escHtml = (s: string) => String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
const fin = (x: unknown) => typeof x === "number" && Number.isFinite(x);
const str = (x: unknown) => typeof x === "string";
const optStr = (x: unknown) => x === undefined || typeof x === "string";
const bool = (x: unknown) => typeof x === "boolean";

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
  } catch { /* bisherige Fassung */ }
  return null;
}

// ---------------------------------------------------------------- 📡-Suche

/** Ein gefundenes Gerät, wie netScan es liefert */
export interface NetDev { ip: string; port: number; kind: string; host?: string; firmware?: string; name?: string }
/** own: eigene Adresse ("" = unbekannt); slots: Maschinen-Plätze (wer ist schon verbunden, an welchem Port) */
export interface NetFindIn { own: string; devs: NetDev[]; slots: { connected: boolean; port: string }[] }
const NET_KEYS = ["net.foundIn", "net.found", "upd.close", "net.none", "net.dupHint", "net.grblUnknown", "net.connectedShort", "net.openPort",
  "net.connectedAs", "net.use"];

export function netFindHtml(t: Tr, d: NetFindIn): string {
  if (str(d.own) && d.devs.every(v => fin(v.port) && str(v.ip) && str(v.kind) && optStr(v.host) && optStr(v.firmware) && optStr(v.name))
    && d.slots.every(s => bool(s.connected) && str(s.port))) {
    const h = ask("net_find", { ...d, tx: texts(t, NET_KEYS) }, ['class="net-find-x"']);
    if (h !== null) return h;
  }
  return netFindTs(t, d);
}
export function netFindTs(t: Tr, x: NetFindIn): string {
  const isDefaultHost = isDefaultHostTs;
  const devs = x.devs;
  const net = x.own ? x.own.replace(/\.\d+$/, ".x") : "";
  // mehrere Maschinen, die man nicht auseinanderhalten kann (gleicher oder Standard-Name)?
  const dupHint = (list: NetDev[]) => {
    const g = list.filter(d => d.kind === "grbl");
    const ips = [...new Set(g.map(d => d.ip))];
    if (ips.length < 2) return "";
    const names = ips.map(ip => g.find(d => d.ip === ip)?.host || "");
    const unclear = names.some(n => !n || isDefaultHost(n)) || new Set(names).size < names.length;
    return unclear ? `<div class="net-find-dup">${esc(t("net.dupHint"))}</div>` : "";
  };
  const label = (d: NetDev) => {
    const parts = [d.firmware, d.name, d.host && isDefaultHost(d.host) ? d.host : ""].filter(Boolean);
    return parts.length ? parts.join(" · ") : t(d.kind === "grbl" ? "net.grblUnknown" : d.kind === "connected" ? "net.connectedShort" : "net.openPort");
  };
  // schon verbunden (die Suche hat dort nicht angeklopft): welche Maschine ist es?
  const busyLabel = (d: NetDev) => {
    const i = x.slots.findIndex(m => m.connected && m.port.includes(d.ip));
    return i >= 0 ? t("net.connectedAs", { n: i + 1 }) : t("net.connectedShort");
  };
  const portHint = (p: number) => p === 23 ? "Telnet" : p === 8080 ? "MKS" : p === 8780 ? "xTool" : "";
  return `
        <div class="net-find-head"><span>${esc(net ? t("net.foundIn", { net, n: devs.length }) : t("net.found", { n: devs.length }))}</span>
          <button class="net-find-x" data-tip="${esc(t("upd.close"))}">✕</button></div>
        ${devs.length ? devs.map(d => `
          <button class="net-find-item${d.kind === "grbl" ? " grbl" : ""}${d.kind === "connected" ? " busy" : ""}" data-addr="${esc(d.ip + ":" + d.port)}"${d.kind === "connected" ? " disabled" : ""}>
            <span class="net-find-dot"></span>
            <span class="net-find-txt">${d.host && !isDefaultHost(d.host)
              ? `<b><span class="net-host">${esc(d.host)}</span><span class="net-ipline">${esc(d.ip)}:${d.port}</span></b>`
              : `<b>${esc(d.ip)}<em>:${d.port}</em></b>`}<small>${esc(label(d))}${portHint(d.port) ? " · " + portHint(d.port) : ""}</small></span>
            <span class="net-find-use">${esc(d.kind === "connected" ? busyLabel(d) : t("net.use"))}</span>
          </button>`).join("") : `<div class="net-find-none">${esc(t("net.none"))}</div>`}
        ${dupHint(devs)}`;
}

// ---------------------------------------------------------------- Port-Auswahl

/** K40 (USB-Gerät, kein serieller Port): n gefundene Boards; Texte roh wie bisher */
export function k40OptsHtml(t: Tr, n: number): string {
  if (Number.isInteger(n) && n >= 0 && n <= 1000) {
    const h = ask("k40_opts", { n, usb: t("m.k40Usb"), notFound: t("m.k40NotFound") }, ['value="k40:0"']);
    if (h !== null) return h;
  }
  return k40OptsTs(t, n);
}
export function k40OptsTs(t: Tr, n: number): string {
  return n
    ? Array.from({ length: n }, (_, i) => `<option value="k40:${i}">🔌 ${t("m.k40Usb")}${n > 1 ? " " + (i + 1) : ""}</option>`).join("")
    : `<option value="k40:0">🔌 ${t("m.k40Usb")} – ${t("m.k40NotFound")}</option>`;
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
  if (bool(d.ruida) && bool(d.net) && str(d.netVal) && d.ports.every(p => str(p.name) && optStr(p.chip) && optStr(p.product))) {
    const h = ask("port_opts", { ...d, tx: texts(t, ["m.ruidaNet", "m.ruidaUsbNone", "m.noPorts", ...HINT_KEYS]) }, []);
    if (h !== null) return h;
  }
  return portOptsTs(t, d);
}
export function portOptsTs(t: Tr, d: PortsIn): string {
  const ruida = d.ruida, NET = d.netVal;
  const list = d.ports.map(p => {
    const extra = [p.chip, p.product].filter(Boolean).join(" · ");
    const hint = ruida ? "" : chipHint(t, p.chip);
    // Namen kommen vom USB-Gerät selbst – nie ungeprüft als HTML einsetzen
    return `<option value="${escHtml(p.name)}" title="${escHtml(hint)}">${ruida ? "🔌 USB: " : ""}${escHtml(p.name)}${extra ? " – " + escHtml(extra) : ""}${hint ? " (" + escHtml(hint) + ")" : ""}</option>`;
  }).join("");
  // Ruida ohne USB-Port: trotzdem zeigen, dass USB geht (Kabel einstecken, Laser einschalten, 🔄)
  const none = ruida ? `<option value="" disabled>🔌 USB: ${escHtml(t("m.ruidaUsbNone"))}</option>` : `<option value="">${t("m.noPorts")}</option>`;
  return (d.net ? `<option value="${NET}">🌐 ${t("m.ruidaNet")}</option>` : "") + (list || none);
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
const MODE_ICON: Record<string, string> = { mill: "🛠️", laser: "🔦", plasma: "🔥" };
/** Port kurz: ohne tcp:// und /dev/cu. bzw. /dev/tty */
export const shortPort = (p: string) => p.replace(/^tcp:\/\//, "").replace(/^\/dev\/(cu\.|tty\.?)?/, "");

/** Ein Platz, wie machineSlots() ihn liefert */
export interface SlotIn {
  id: string; active: boolean; connected: boolean; state: string; mode: string; port: string; firmware: string;
  info: { host?: string; name?: string };
  job: { active: boolean; acked: number; total: number; paused: boolean };
}
/** canAdd: ➕ zeigen (die ausgewählte Maschine ist verbunden) */
export interface SlotsIn { slots: SlotIn[]; canAdd: boolean }

export function slotsHtml(t: Tr, d: SlotsIn): string {
  const ok = bool(d.canAdd) && d.slots.every(s => [s.id, s.state, s.mode, s.port, s.firmware].every(str) && bool(s.active) && bool(s.connected)
    && !!s.info && optStr(s.info.host) && optStr(s.info.name) && !!s.job && bool(s.job.active) && bool(s.job.paused) && fin(s.job.acked) && fin(s.job.total));
  if (ok) {
    const n = d.slots.filter(s => s.connected).length;
    const must = ['<div class="m-slots-btns">'];
    if (n >= 2) must.push('<button type="button" id="m-stop-all"');
    if (d.canAdd) must.push('id="m-slot-add"');
    const keys = ["ms.title", "ms.selectTip", "ms.notConnected", "ms.machineN", "ms.add", "ms.stopAll", "ms.stopAllTip", ...d.slots.map(s => "mode." + s.mode)];
    const h = ask("m_slots", { ...d, tx: texts(t, keys) }, must);
    // jeder Platz muss da sein (Auswählen geht über data-id), „Alle stoppen“ genau dann, wenn zwei oder mehr verbunden sind
    if (h !== null && h.split('<button type="button" class="m-slot').length - 1 === d.slots.length && h.includes('id="m-stop-all"') === n >= 2) return h;
  }
  return slotsTs(t, d);
}
export function slotsTs(t: Tr, d: SlotsIn): string {
  const n = d.slots.filter(s => s.connected).length;
  const rows = d.slots.map((s, i) => {
    const st = s.connected ? (s.state || "Idle") : "Offline";
    const pct = s.job.total ? Math.round((s.job.acked / s.job.total) * 100) : 0;
    const sub = s.connected ? [s.info.host || s.info.name || s.firmware, shortPort(s.port)].filter(Boolean).join(" · ") : t("ms.notConnected");
    const icon = Object.prototype.hasOwnProperty.call(MODE_ICON, s.mode) ? MODE_ICON[s.mode] : "";
    return `<button type="button" class="m-slot${s.active ? " active" : ""}" data-id="${escHtml(s.id)}" data-tip="${escHtml(t("ms.selectTip"))}">
          <span class="m-slot-dot ${slotStateClass(st)}"></span>
          <span class="m-slot-text"><b>${icon} ${escHtml(t("ms.machineN", { n: i + 1 }))} · ${escHtml(t("mode." + s.mode))}</b>
            <small>${escHtml(sub)}</small></span>
          ${s.job.active ? `<span class="m-slot-job">${pct} %${s.job.paused ? " ⏸" : ""}</span>` : ""}
        </button>`;
  }).join("");
  return `<div class="m-slots-title">${escHtml(t("ms.title"))}</div>${rows}
      <div class="m-slots-btns">
        ${d.canAdd ? `<button type="button" id="m-slot-add" class="btn-secondary btn-compact">➕ ${escHtml(t("ms.add"))}</button>` : ""}
        ${n >= 2 ? `<button type="button" id="m-stop-all" class="btn-secondary btn-compact btn-danger-outline" data-tip="${escHtml(t("ms.stopAllTip"))}">⛔ ${escHtml(t("ms.stopAll"))}</button>` : ""}
      </div>`;
}
