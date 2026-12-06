/**
 * LISTEN BEIM VERBINDEN als HTML – ohne Fenster, damit es auch in Tests läuft:
 * 📡-Suche (gefundene Geräte), Port-Auswahl (USB/seriell, K40) und die Maschinen-Plätze mit „Alle stoppen“.
 * Gebaut in Rust (src-wasm/connlist.rs); die *Ts-Fassungen sind die bisherigen (vorher direkt in src/connection.ts)
 * und springen ein, wenn Rust nicht antwortet, ein Wert keine Zahl ist oder ein wichtiger Knopf fehlt.
 * NUR DAS HTML: Suchen, Verbinden, Auswählen und Stoppen bleiben in connection.ts (Knöpfe über ids/Klassen).
 * SICHERHEIT: Soll „Alle stoppen“ da sein, nimmt slotsHtml das Rust-Ergebnis nur, wenn id="m-stop-all" darin steht.
 * tests/connListRust.test.ts
 */
import { rustNow } from "../wasm/rustNow.ts";

/** wie esc() in der 📡-Suche (4 Zeichen) */
const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
/** wie escHtml() in connection.ts (5 Zeichen) */
const escHtml = (s: string) => String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
const fin = (x: unknown) => typeof x === "number" && Number.isFinite(x);
const str = (x: unknown) => typeof x === "string";
const bool = (x: unknown) => typeof x === "boolean";

function ask(cmd: string, a: unknown, must: string[]): string | null {
  try {
    const r = rustNow<{ html: string }>(cmd, a);
    if (r && typeof r.html === "string" && must.every(m => r.html.includes(m))) return r.html;
  } catch { /* bisherige Fassung */ }
  return null;
}

// ---------------------------------------------------------------- 📡-Suche

/** Ein gefundenes Gerät. host: nur ein eigener Name (Standard-Namen stehen schon in label), hint: Telnet/MKS/xTool oder "" */
export interface NetDev { ip: string; port: number; kind: string; host: string; label: string; hint: string; use: string }
/** Texte schon übersetzt; dup: Hinweis „mehrere gleiche Maschinen“ oder "" */
export interface NetFindIn { head: string; closeTip: string; none: string; dup: string; devs: NetDev[] }

export function netFindHtml(d: NetFindIn): string {
  if ([d.head, d.closeTip, d.none, d.dup].every(str) && d.devs.every(v => fin(v.port) && [v.ip, v.kind, v.host, v.label, v.hint, v.use].every(str))) {
    const h = ask("net_find", d, ['class="net-find-x"']);
    if (h !== null) return h;
  }
  return netFindTs(d);
}
export function netFindTs(x: NetFindIn): string {
  const devs = x.devs;
  return `
        <div class="net-find-head"><span>${esc(x.head)}</span>
          <button class="net-find-x" data-tip="${esc(x.closeTip)}">✕</button></div>
        ${devs.length ? devs.map(d => `
          <button class="net-find-item${d.kind === "grbl" ? " grbl" : ""}${d.kind === "connected" ? " busy" : ""}" data-addr="${esc(d.ip + ":" + d.port)}"${d.kind === "connected" ? " disabled" : ""}>
            <span class="net-find-dot"></span>
            <span class="net-find-txt">${d.host
              ? `<b><span class="net-host">${esc(d.host)}</span><span class="net-ipline">${esc(d.ip)}:${d.port}</span></b>`
              : `<b>${esc(d.ip)}<em>:${d.port}</em></b>`}<small>${esc(d.label)}${d.hint ? " · " + d.hint : ""}</small></span>
            <span class="net-find-use">${esc(d.use)}</span>
          </button>`).join("") : `<div class="net-find-none">${esc(x.none)}</div>`}
        ${x.dup ? `<div class="net-find-dup">${esc(x.dup)}</div>` : ""}`;
}

// ---------------------------------------------------------------- Port-Auswahl

/** K40 (USB-Gerät, kein serieller Port): n gefundene Boards; Texte roh wie bisher */
export interface K40In { n: number; usb: string; notFound: string }
export function k40OptsHtml(d: K40In): string {
  if (Number.isInteger(d.n) && d.n >= 0 && d.n <= 1000 && str(d.usb) && str(d.notFound)) {
    const h = ask("k40_opts", d, ['value="k40:0"']);
    if (h !== null) return h;
  }
  return k40OptsTs(d);
}
export function k40OptsTs(d: K40In): string {
  const n = d.n;
  return n
    ? Array.from({ length: n }, (_, i) => `<option value="k40:${i}">🔌 ${d.usb}${n > 1 ? " " + (i + 1) : ""}</option>`).join("")
    : `<option value="k40:0">🔌 ${d.usb} – ${d.notFound}</option>`;
}

/** Serielle Ports. Namen kommen vom USB-Gerät selbst – werden maskiert. extra: Chip · Produkt, hint: Hinweis zum Chip */
export interface PortOpt { name: string; extra: string; hint: string }
export interface PortsIn {
  ruida: boolean; net: boolean; netVal: string; ports: PortOpt[];
  /** Texte: m.ruidaNet (roh), m.ruidaUsbNone (maskiert), m.noPorts (roh) */
  ruidaNet: string; ruidaUsbNone: string; noPorts: string;
}
export function portOptsHtml(d: PortsIn): string {
  if (bool(d.ruida) && bool(d.net) && [d.netVal, d.ruidaNet, d.ruidaUsbNone, d.noPorts].every(str) && d.ports.every(p => [p.name, p.extra, p.hint].every(str))) {
    const h = ask("port_opts", d, []);
    if (h !== null) return h;
  }
  return portOptsTs(d);
}
export function portOptsTs(d: PortsIn): string {
  const ruida = d.ruida;
  const list = d.ports.map(p => {
    const extra = p.extra, hint = p.hint;
    return `<option value="${escHtml(p.name)}" title="${escHtml(hint)}">${ruida ? "🔌 USB: " : ""}${escHtml(p.name)}${extra ? " – " + escHtml(extra) : ""}${hint ? " (" + escHtml(hint) + ")" : ""}</option>`;
  }).join("");
  const none = ruida ? `<option value="" disabled>🔌 USB: ${escHtml(d.ruidaUsbNone)}</option>` : `<option value="">${d.noPorts}</option>`;
  return (d.net ? `<option value="${d.netVal}">🌐 ${d.ruidaNet}</option>` : "") + (list || none);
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

/** Ein Platz. state: GRBL-Zustand oder "Offline"; name: „Maschine n“, modeText: Name der Betriebsart; job null = kein Job */
export interface SlotRow { id: string; active: boolean; state: string; mode: string; name: string; modeText: string; sub: string; job: { pct: number; paused: boolean } | null }
/** add: Text für ➕ oder null (nicht zeigen); stopAll: Texte für ⛔ oder null (nicht zeigen) */
export interface SlotsIn { title: string; selectTip: string; rows: SlotRow[]; add: string | null; stopAll: { label: string; tip: string } | null }

export function slotsHtml(d: SlotsIn): string {
  const ok = [d.title, d.selectTip].every(str) && (d.add === null || str(d.add)) && (d.stopAll === null || (str(d.stopAll.label) && str(d.stopAll.tip)))
    && d.rows.every(r => [r.id, r.state, r.mode, r.name, r.modeText, r.sub].every(str) && bool(r.active) && (r.job === null || (fin(r.job.pct) && bool(r.job.paused))));
  if (ok) {
    const must = ['<div class="m-slots-btns">'];
    if (d.stopAll) must.push('id="m-stop-all"');
    if (d.add !== null) must.push('id="m-slot-add"');
    const h = ask("m_slots", d, must);
    // jeder Platz muss da sein (Auswählen geht über data-id)
    if (h !== null && h.split('<button type="button" class="m-slot').length - 1 === d.rows.length) return h;
  }
  return slotsTs(d);
}
export function slotsTs(d: SlotsIn): string {
  const rows = d.rows.map(s => {
    return `<button type="button" class="m-slot${s.active ? " active" : ""}" data-id="${escHtml(s.id)}" data-tip="${escHtml(d.selectTip)}">
          <span class="m-slot-dot ${slotStateClass(s.state)}"></span>
          <span class="m-slot-text"><b>${Object.prototype.hasOwnProperty.call(MODE_ICON, s.mode) ? MODE_ICON[s.mode] : ""} ${escHtml(s.name)} · ${escHtml(s.modeText)}</b>
            <small>${escHtml(s.sub)}</small></span>
          ${s.job ? `<span class="m-slot-job">${s.job.pct} %${s.job.paused ? " ⏸" : ""}</span>` : ""}
        </button>`;
  }).join("");
  return `<div class="m-slots-title">${escHtml(d.title)}</div>${rows}
      <div class="m-slots-btns">
        ${d.add !== null ? `<button type="button" id="m-slot-add" class="btn-secondary btn-compact">➕ ${escHtml(d.add)}</button>` : ""}
        ${d.stopAll ? `<button type="button" id="m-stop-all" class="btn-secondary btn-compact btn-danger-outline" data-tip="${escHtml(d.stopAll.tip)}">⛔ ${escHtml(d.stopAll.label)}</button>` : ""}
      </div>`;
}
