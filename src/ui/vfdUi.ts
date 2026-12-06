/**
 * FREQUENZUMRICHTER-FENSTER (VFD): Oberfläche und kleine Entscheidungen ohne Fenster – für ui/vfdPanel.ts, damit es
 * auch in Tests läuft. Gerechnet und gebaut wird in Rust (src-wasm/vfdui.rs, Befehle vfd_panel und vfd_ui); die
 * *Ts-Fassungen sind die bisherigen und springen ein, wenn Rust nicht antwortet – kein Knopf wartet auf Rust.
 * Die Verbindung zum Umrichter selbst (Modbus) läuft wie bisher in der App (src-tauri/src/vfd.rs, modbus.rs).
 * tests/vfdUiRust.test.ts
 */
import { rustNow, rustNowIfKnown } from "../wasm/rustNow.ts";
import { escapeAttr, escapeHtml } from "../i18n/htmlEsc.ts";

export type Tr = (key: string) => string;
/** Text-Schlüssel mit Werten – das Fenster setzt sie mit t() ein (Zoll usw.) */
export interface KeyText { k: string; p?: Record<string, string | number> }
export interface VfdStatus { rpm: number | null; hz: number | null; fault: number | null }
/** was showStatus anzeigt; fault fehlt = Störungszeile nicht anfassen */
export interface VfdStatusView { state: KeyText; on: boolean; fault?: KeyText | null; danger?: boolean }

export const VFD_UNITS = ["hz100", "hz10", "rpm", "percent100"] as const;

/** fremde Namen in HTML (wie bisher in vfdPanel.ts: auch ' maskiert) */
export function vfdEsc(v: string): string {
  return String(v).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
}

// ---------------------------------------------------------------------------------------------------------------------
// Oberfläche

let keys: string[] | null = null;

export function vfdPanelHtmlWith(tr: Tr): string {
  try {
    if (!keys) keys = rustNowIfKnown<{ keys: string[] }>("vfd_panel", { keys: true })?.keys ?? null;
    if (keys) {
      const tx: Record<string, string> = {};
      for (const k of keys) tx[k] = tr(k);
      const r = rustNow<{ html: string }>("vfd_panel", { tx });
      if (r && typeof r.html === "string" && r.html.includes('id="vfd-stop"')) return r.html;
    }
  } catch { /* bisherige Fassung */ }
  return vfdPanelHtmlTs(tr);
}

export function vfdPanelHtmlTs(tr: Tr): string {
  const t = tr;
  const esc = vfdEsc;
  const T = (key: string) => `<span data-i18n="${key}">${escapeHtml(tr(key))}</span>`;
  const tip = (key: string) => `data-i18n-tip="${key}" data-tip="${escapeAttr(tr(key))}"`;
  const unitOpts = () => VFD_UNITS.map(u => `<option value="${u}" data-i18n="vfd.unit.${u}">${esc(t("vfd.unit." + u))}</option>`).join("");
  const readOpts = `<option value="holding">03</option><option value="input">04</option>`;
  const reg = (k: string, label: string, extra = "") =>
    `<label class="ws-field" ${tip(label + "Tip")}><span>${T(label)}</span><input type="text" data-r="${k}" spellcheck="false" ${extra}></label>`;
  return `
    <div class="menu-section-unified only-mill" id="vfd-section">
      <h3 class="menu-trigger">${T("vfd.title")}</h3>
      <div class="menu-body rp-box">
        <div class="tool-scope">${T("vfd.intro")}</div>

        <label class="ws-field" ${tip("vfd.linkTip")}><span>${T("vfd.link")}</span><select id="vfd-link">
          <option value="rtu" data-i18n="vfd.linkRtu">${esc(t("vfd.linkRtu"))}</option>
          <option value="tcp" data-i18n="vfd.linkTcp">${esc(t("vfd.linkTcp"))}</option>
        </select></label>
        <div id="vfd-rtu">
          <div style="display:flex; gap:6px; align-items:flex-end;">
            <label class="ws-field" style="flex:1; min-width:0;" ${tip("vfd.portTip")}><span>${T("vfd.port")}</span><select id="vfd-port"></select></label>
            <button id="vfd-scan" class="btn-secondary btn-compact" style="flex:0 0 auto;" ${tip("vfd.scanTip")}>🔄</button>
          </div>
          <div class="ws-hostport">
            <label class="ws-field"><span>${T("vfd.baud")}</span><select id="vfd-baud">
              ${[4800, 9600, 19200, 38400, 57600, 115200].map(b => `<option value="${b}">${b}</option>`).join("")}
            </select></label>
            <label class="ws-field" ${tip("vfd.parityTip")}><span>${T("vfd.parity")}</span><select id="vfd-parity">
              <option value="N" data-i18n="vfd.parityN">${esc(t("vfd.parityN"))}</option>
              <option value="E" data-i18n="vfd.parityE">${esc(t("vfd.parityE"))}</option>
              <option value="O" data-i18n="vfd.parityO">${esc(t("vfd.parityO"))}</option>
            </select></label>
          </div>
        </div>
        <label class="ws-field" id="vfd-tcp" ${tip("vfd.hostTip")}><span>${T("vfd.host")}</span><input type="text" id="vfd-host" placeholder="192.168.1.60:502" spellcheck="false"></label>
        <div class="ws-hostport">
          <label class="ws-field" ${tip("vfd.unitTip")}><span>${T("vfd.unitAddr")}</span><input type="number" id="vfd-unit" min="1" max="247" step="1"></label>
          <label class="ws-field" ${tip("vfd.profileTip")}><span>${T("vfd.profile")}</span><select id="vfd-profile"></select></label>
        </div>
        <div class="ws-hostport">
          <label class="ws-field" ${tip("vfd.maxRpmTip")}><span>${T("vfd.maxRpm")}</span><input type="number" id="vfd-max-rpm" min="1" step="1000"></label>
          <label class="ws-field" ${tip("vfd.maxHzTip")}><span>${T("vfd.maxHz")}</span><input type="number" id="vfd-max-hz" min="1" step="10"></label>
        </div>

        <details id="vfd-map" class="vfd-map">
          <summary>${T("vfd.map")}</summary>
          <div class="tool-scope">${T("vfd.mapHint")}</div>
          <div class="ws-hostport">${reg("controlReg", "vfd.r.control")}${reg("speedReg", "vfd.r.speed")}</div>
          <div class="ws-hostport">${reg("cmdFwd", "vfd.r.fwd")}${reg("cmdRev", "vfd.r.rev")}${reg("cmdStop", "vfd.r.stop")}</div>
          <label class="ws-field"><span>${T("vfd.r.speedUnit")}</span><select data-r="speedUnit">${unitOpts()}</select></label>
          <div class="ws-hostport">${reg("actualReg", "vfd.r.actual", `placeholder="–"`)}
            <label class="ws-field" ${tip("vfd.r.readTip")}><span>${T("vfd.r.read")}</span><select data-r="actualRead">${readOpts}</select></label></div>
          <label class="ws-field"><span>${T("vfd.r.actualUnit")}</span><select data-r="actualUnit">${unitOpts()}</select></label>
          <div class="ws-hostport">${reg("faultReg", "vfd.r.fault", `placeholder="–"`)}
            <label class="ws-field" ${tip("vfd.r.readTip")}><span>${T("vfd.r.read")}</span><select data-r="faultRead">${readOpts}</select></label></div>
          <button id="vfd-copy" class="btn-secondary btn-compact" ${tip("vfd.copyTip")}>⧉ ${T("vfd.copy")}</button>
        </details>

        <button id="vfd-connect" class="btn-primary"></button>

        <div id="vfd-live" style="display:none;">
          <div class="sp-state-row"><span id="vfd-state" class="sp-state sp-off"></span></div>
          <div id="vfd-fault" class="tool-scope"></div>
          <div class="prop-row" ${tip("vfd.rpmTip")}>${T("vfd.rpm")}<input type="number" id="vfd-rpm" min="0" step="100" class="prop-input">
            <button id="vfd-set" class="btn-secondary btn-compact">${T("vfd.set")}</button></div>
          <div class="sp-btns">
            <button id="vfd-fwd" class="btn-primary" ${tip("vfd.fwdTip")}>↻ ${T("vfd.fwd")}</button>
            <button id="vfd-rev" class="btn-secondary" ${tip("vfd.revTip")}>↺ ${T("vfd.rev")}</button>
          </div>
          <button id="vfd-stop" class="btn-secondary sp-stop" ${tip("vfd.stopTip")}>■ ${T("vfd.stop")}</button>
        </div>
      </div>
    </div>`;
}

// ---------------------------------------------------------------------------------------------------------------------
// kleine Entscheidungen (Rust zuerst, sonst die bisherige Rechnung)

function ui<T>(args: Record<string, unknown>): T | null {
  try { return rustNowIfKnown<T>("vfd_ui", args); } catch { return null; }
}

/** Register-Eingabe "0x2000", "2000h" oder dezimal -> Zahl 0 … 65535 (null = leer/ungültig) */
export function vfdReg(v: string): number | null {
  const r = ui<{ n: number | null }>({ op: "reg", v });
  return r && (r.n === null || typeof r.n === "number") ? r.n : vfdRegTs(v);
}
export function vfdRegTs(v: string): number | null {
  const x = v.trim().toLowerCase();
  if (!x) return null;
  const n = x.startsWith("0x") ? parseInt(x.slice(2), 16) : x.endsWith("h") ? parseInt(x.slice(0, -1), 16) : Number(x);
  return Number.isInteger(n) && n >= 0 && n <= 0xFFFF ? n : null;
}

/** Fehler aus Rust (modbus.rs / vfd.rs) -> Text-Schlüssel (raw = Meldung unverändert zeigen) */
export function vfdErr(m: string): KeyText | { raw: string } {
  const r = ui<KeyText | { raw: string }>({ op: "err", m });
  return r && ("k" in r || "raw" in r) ? r : vfdErrTs(m);
}
export function vfdErrTs(m: string): KeyText | { raw: string } {
  if (m.startsWith("modbus-timeout")) return { k: "vfd.err.timeout" };
  if (m.startsWith("modbus-crc")) return { k: "vfd.err.crc" };
  if (m.startsWith("modbus-exception")) return { k: "vfd.err.exception", p: { code: m.split(":")[1]?.trim() || "?" } };
  if (m.startsWith("modbus-frame")) return { k: "vfd.err.frame" };
  if (m.startsWith("modbus-io")) return { k: "vfd.err.io", p: { e: m.slice(m.indexOf(":") + 1).trim() } };
  if (m === "vfd-unit") return { k: "vfd.err.unit" };
  if (m === "vfd-range") return { k: "vfd.err.range" };
  if (m === "vfd-profile") return { k: "vfd.err.profile" };
  if (m === "not connected") return { k: "vfd.err.notConnected" };
  return { raw: m };
}

/** Anzeige von Ist-Drehzahl und Störung (st = null: keine Antwort) */
export function vfdStatusView(st: VfdStatus | null): VfdStatusView {
  const r = ui<VfdStatusView>({ op: "status", st });
  return r && r.state && typeof r.state.k === "string" ? r : vfdStatusViewTs(st);
}
export function vfdStatusViewTs(st: VfdStatus | null): VfdStatusView {
  if (!st) return { state: { k: "vfd.noAnswer" }, on: false };
  const running = (st.hz ?? 0) > 0.05;
  return {
    state: st.rpm === null ? { k: "vfd.noActual" } : { k: "vfd.actual", p: { rpm: Math.round(st.rpm), hz: (st.hz ?? 0).toFixed(1) } },
    on: running,
    fault: st.fault === null ? null : st.fault === 0 ? { k: "vfd.faultNone" } : { k: "vfd.fault", p: { code: st.fault } },
    danger: !!st.fault,
  };
}

/** Zahlenfelder des Fensters: Eingabe -> gespeicherter Wert (ungültig/zu klein = Standard, zu groß = Grenze) */
export const VFD_FIELDS: Record<string, [number, number, number]> = {
  "vfd-baud": [1200, 921600, 9600], "vfd-unit": [1, 247, 1], "vfd-max-rpm": [1, 100000, 24000], "vfd-max-hz": [1, 3000, 400],
};
export function vfdField(id: string, v: string, maxRpm: number): number {
  const r = ui<{ v: number }>({ op: "field", id, v, maxRpm });
  return r && typeof r.v === "number" ? r.v : vfdFieldTs(id, v, maxRpm);
}
export function vfdFieldTs(id: string, v: string, maxRpm: number): number {
  const n = (v: string, min: number, max: number, def: number) => { const x = Number(v); return Number.isFinite(x) && x >= min ? Math.min(max, x) : def; };
  if (id === "vfd-rpm") return n(v, 0, maxRpm, 0);
  const [min, max, def] = VFD_FIELDS[id] ?? [0, 0, 0];
  const x = n(v, min, max, def);
  return id === "vfd-unit" ? Math.round(x) : x;
}

/** Drehzahl für „Setzen“: 0 … maxRpm, Unsinn = 0 */
export function vfdSetRpm(v: string, maxRpm: number): number {
  const r = ui<{ v: number }>({ op: "setRpm", v, maxRpm });
  return r && typeof r.v === "number" ? r.v : vfdSetRpmTs(v, maxRpm);
}
export function vfdSetRpmTs(v: string, maxRpm: number): number {
  return Math.max(0, Math.min(maxRpm, Number(v) || 0));
}
