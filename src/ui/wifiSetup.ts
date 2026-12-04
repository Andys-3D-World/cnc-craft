/**
 * WLAN EINRICHTEN (Reiter „Maschine“ → Verbindung → 📶 WLAN einrichten)
 *
 * Heimnetz-Name und Passwort (oder eigenes WLAN des Boards) sicher ans Board schicken –
 * auch mit Sonderzeichen, die GRBL sonst unterwegs „verschluckt“ (! ? ~, Umlaute, ( ) ;).
 * Welche Zeichen wo Probleme machen und wie sie umgangen werden: wifiCodec.ts.
 *
 * Die Zeile mit dem Passwort wird nie ins Protokoll/die Konsole geschrieben.
 * 📡 Suchen: das Board selbst sucht WLANs in der Nähe ([ESP410]) – Name anklicken statt abtippen.
 */
import { invoke } from "@tauri-apps/api/core";
import { t } from "../i18n/i18n";
import { machine, sendAndWait, MACHINE_EVENT } from "../machine";
import { analyze, planWifi, WifiFw, WifiMode, WifiPlan, parseApList, signalBars, ApInfo, hostSlug, isDefaultHost, hostLine } from "../wifiCodec";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}
const KEY_HOST = "cnc_craft_wifi_web_host";
const KEY_BOARD = "cnc_craft_wifi_board";

/** Board-Auswahl im WLAN-Dialog (falls die Erkennung danebenliegt) */
export type WifiBoard = "auto" | "mks" | "esp32" | "fluidnc" | "grblhal";
const BOARD_CHOICES: WifiBoard[] = ["auto", "mks", "esp32", "fluidnc", "grblhal"];

/** Was ist erkannt? */
function detectBoard(): WifiBoard | "none" {
  const fw = wifiFirmware();
  if (fw === "esp32") return isMksWifi() ? "mks" : "esp32";
  return fw;
}

/** Gewählt oder erkannt -> Firmware-Art + MKS-Nummern ja/nein */
function resolveBoard(choice: WifiBoard): { fw: WifiFw; mks: boolean } {
  const b = choice === "auto" ? detectBoard() : choice;
  if (b === "none") return { fw: "none", mks: false };
  if (b === "mks") return { fw: "esp32", mks: true };
  return { fw: b as WifiFw, mks: false };
}

/** Welche Firmware-Familie hängt dran? */
export function wifiFirmware(): WifiFw {
  if (!machine.connected || machine.protocol !== "grbl") return "none";
  if (machine.firmware === "FluidNC") return "fluidnc";
  if (machine.firmware === "grblHAL") return "grblhal";
  if (machine.firmware === "Grbl_ESP32" || /MKS|DLC32|ESP32/i.test(machine.info.name + " " + machine.info.fw + " " + machine.info.raw.join(" "))) return "esp32";
  // Netzwerk-Verbindung = hat sicher WLAN; Rest (Arduino-GRBL) hat keins
  if (machine.port.startsWith("tcp://")) return "esp32";
  return "none";
}

/**
 * MKS DLC32 MAX (und neuere MKS-Firmware): WLAN steht in $50–$54 statt [ESP100]/[ESP101].
 * Erkennbar an $53 in den Einstellungen oder am Namen „DLC32 MAX“.
 */
export function isMksWifi(): boolean {
  return machine.settings.has("$53") || /DLC32\s*MAX/i.test(`${machine.info.name} ${machine.info.fw}`);
}

/**
 * Das Board nach WLANs in der Nähe suchen lassen ([ESP410]).
 * Der erste Aufruf startet oft erst die Suche und liefert eine leere Liste – dann kurz warten und nochmal.
 */
export async function scanBoardNetworks(cancelled: () => boolean = () => false, fw: WifiFw = wifiFirmware()): Promise<ApInfo[]> {
  if (fw === "grblhal") return scanHalNetworks(cancelled);
  for (let attempt = 0; attempt < 4; attempt++) {
    if (cancelled() || !machine.connected) return [];
    const lines: string[] = [];
    const grab = (e: Event) => {
      const d = (e as CustomEvent).detail;
      if (d?.type === "text" && d.data?.text) lines.push(String(d.data.text));
    };
    window.addEventListener(MACHINE_EVENT, grab);
    try {
      const a = await sendAndWait("[ESP410]", 12000, true);
      await new Promise(r => setTimeout(r, 400)); // Rest der Antwort abwarten
      if (!a.ok && !lines.length) throw new Error("scan-failed");
    } finally {
      window.removeEventListener(MACHINE_EVENT, grab);
    }
    const aps = parseApList(lines);
    if (aps.length) return aps;
    if (cancelled()) return [];
    await new Promise(r => setTimeout(r, 2500));
  }
  return [];
}

/**
 * grblHAL: [ESP410] versteht nur die Weboberfläche (Plugin WebUI), über USB/Telnet kommt „Fehler 1“.
 * Darum die Liste per HTTP holen: http://IP/command?plain=[ESP410] – Antwort ist JSON wie bei ESP3D.
 * Die IP: von der WLAN-Verbindung, sonst aus „$I“ ([IP:…] o. Ä.).
 */
async function scanHalNetworks(cancelled: () => boolean): Promise<ApInfo[]> {
  const host = tcpHost() || halIp(await ask("$I"));
  if (!host) throw new Error("hal-no-ip");
  for (let attempt = 0; attempt < 3; attempt++) {
    if (cancelled()) return [];
    let body: string;
    try { body = await invoke<string>("esp_web_command", { host, command: "[ESP410]" }); }
    catch (e) { throw new Error(String(e).includes("auth") ? "hal-auth" : "hal-web"); }
    const aps = parseApList([body]);
    if (aps.length) return aps;
    // erster Aufruf startet oft erst die Suche
    await new Promise(r => setTimeout(r, 2500));
  }
  return [];
}

/** IP aus der $I-Antwort von grblHAL (Heimnetz-IP bevorzugt, 0.0.0.0 = noch keine) */
export function halIp(lines: string[]): string {
  let ap = "";
  for (const l of lines) {
    const m = l.match(/\b(AP\s*)?IP\s*[:=]\s*(\d{1,3}(?:\.\d{1,3}){3})/i);
    if (!m || m[2] === "0.0.0.0") continue;
    if (m[1] || m[2] === BOARD_AP_IP) ap = ap || m[2];
    else return m[2];
  }
  return ap;
}

/** Adresse, unter der das Board sein eigenes WLAN aufmacht (ESP32-Boards, solange sie kein Heimnetz kennen) */
export const BOARD_AP_IP = "192.168.4.1";

/** Verbunden über WLAN? Dann ist die Weboberfläche unter derselben IP */
function tcpHost(): string {
  return machine.port.startsWith("tcp://") ? machine.port.slice(6).replace(/:\d+$/, "") : "";
}

/** Adresse der Weboberfläche: bei WLAN-Verbindung die IP der Verbindung, sonst das eigene WLAN des Boards */
function defaultHost(): string {
  return tcpHost() || BOARD_AP_IP;
}

/** Befehl über die Leitung schicken und die Antwortzeilen einsammeln */
async function ask(cmd: string): Promise<string[]> {
  const lines: string[] = [];
  const grab = (e: Event) => {
    const d = (e as CustomEvent).detail;
    const txt = d?.type === "text" ? String(d.data?.text || "") : d?.type === "setting" ? `${d.data?.key}=${d.data?.value}` : "";
    if (txt) lines.push(txt.trim());
  };
  window.addEventListener(MACHINE_EVENT, grab);
  try { await sendAndWait(cmd, 3000, true); await new Promise(r => setTimeout(r, 150)); }
  catch { /* egal */ }
  finally { window.removeEventListener(MACHINE_EVENT, grab); }
  return lines;
}

export interface BoardWifi { mode: string; ip: string; apName: string }

/**
 * Was macht das WLAN des Boards gerade?
 * 1. "$I" (Grbl_ESP32 / MKS DLC32 / MKS MAX) meldet z. B.
 *      [MSG:Mode=STA:SSID=MeinNetz:Status=Connected:IP=192.168.99.38:MAC=…]
 *      [MSG:Mode=AP:SSDI=MKS_DLC:IP=192.168.4.1:MAC=…]
 * 2. Sonst ESP3D-Befehle (FluidNC u. a.): [ESP110] Funk-Art, [ESP111] aktuelle IP
 */
export function parseWifiInfo(lines: string[]): BoardWifi | null {
  let res: BoardWifi | null = null;
  for (const l of lines) {
    const m = l.match(/Mode=(STA|AP)\b(.*)/i);
    if (!m) continue;
    const mode = m[1].toUpperCase();
    const ip = (m[2].match(/IP=(\d{1,3}(?:\.\d{1,3}){3})/) || [])[1] || "";
    const name = (m[2].match(/:SS[DI]{2}=([^:\]]*)/i) || [])[1] || "";
    const connected = !/Status=Not/i.test(m[2]);
    if (mode === "STA" && connected && ip && ip !== "0.0.0.0") return { mode, ip, apName: res?.apName || "" };
    if (mode === "AP") res = { mode, ip: ip || BOARD_AP_IP, apName: name };
    else if (!res) res = { mode, ip: "", apName: "" };
  }
  return res;
}

export async function readBoardWifi(fw: WifiFw): Promise<BoardWifi> {
  if (fw === "esp32") {
    const r = parseWifiInfo(await ask("$I"));
    if (r) return r;
  }
  const pick = (lines: string[], re: RegExp) => { for (const l of lines) { const m = l.match(re); if (m) return m[1].trim(); } return ""; };
  const mode = pick(await ask("[ESP110]"), /(?:ESP110|Radio\/Mode|WiFi\/Mode)\s*=\s*(\S+)/i);
  const ip = pick(await ask("[ESP111]"), /^(?:IP:?\s*)?(\d{1,3}(?:\.\d{1,3}){3})$/);
  return { mode: mode.toUpperCase(), ip: ip === "0.0.0.0" ? "" : ip, apName: "" };
}

/** Der Rechner ist im 192.168.4.x-Netz des Boards? (dann ist die Board-WLAN-Adresse richtig) */
function isApIp(ip: string): boolean { return ip === BOARD_AP_IP; }

/** Text mit Klasse (für Hinweise, Chips, Ergebnis) */
interface Cls { cls: string; text: string }
/** Was das Fenster gerade zeigt – alles schon übersetzt, als Text. Das Passwort steht hier NIE drin */
interface WifiModel {
  check: { chips: Cls[] | null; line: Cls | null; notes: string[] };
  hint: Cls;
  guide: { full: boolean; title: string; now: Cls; steps: string[]; btn: string; tip: string } | null;
  guideShown: boolean;  // versteckt behält die Anleitung ihren letzten Inhalt (wie bisher)
  hostRow: boolean;
  ping: Cls;
  cmds: string;
  send: boolean;      // Senden gesperrt
  scanBusy: boolean;
  scanShown: boolean;
  apsShown: boolean;
  aps: { busy: string; list: { ssid: string; tip: string; bars: string; lock: string }[]; note: string };
  result: { cls: string; text: string; btn: string; join: Cls | null };
}

/** Stand beim Öffnen: gewähltes Board, Firmware, feste Texte */
function wifiStart() {
  let boardChoice: WifiBoard = "auto";
  try { const v = localStorage.getItem(KEY_BOARD) as WifiBoard | null; if (v && BOARD_CHOICES.includes(v)) boardChoice = v; } catch { /* egal */ }
  // ohne Verbindung keine Auswahl erzwingen
  const { fw, mks } = machine.connected ? resolveBoard(boardChoice) : { fw: "none" as WifiFw, mks: false };
  const detected = detectBoard();
  const boardLabel = (b: WifiBoard | "none") => t("wifi.b." + b);
  const fwName = [machine.firmware, machine.version].filter(Boolean).join(" ") + (machine.info.name ? ` · ${machine.info.name}` : "");
  const tx = {
    title: `📶 ${t("wifi.title")}`,
    board: t("wifi.board", { fw: fwName || "?" }),
    bLabel: t("wifi.b.label"), bTip: t("wifi.b.tip"),
    boards: BOARD_CHOICES.map(b => ({ value: b, label: b === "auto" ? t("wifi.b.auto", { b: boardLabel(detected) }) : boardLabel(b), selected: b === boardChoice })),
    sta: ` 🏠 ${t("wifi.sta")}`, ap: ` 📡 ${t("wifi.ap")}`,
    ssid: t("wifi.ssid"), scanTip: t("wifi.scanTip"),
    pw: t("wifi.pw"), showPw: t("wifi.showPw"),
    name: t("wifi.name"), namePh: t("wifi.namePh"), nameTip: t("wifi.nameTip"),
    host: t("wifi.host"), pingTip: t("wifi.pingTip"),
    cmds: t("wifi.cmds"), cancel: t("dlg.cancel"), send: `📶 ${t("wifi.send")}`,
  };
  return { boardChoice, fw, mks, tx };
}
type WifiStart = ReturnType<typeof wifiStart>;

export function openWifiSetup(log: (s: string) => void) {
  document.getElementById("wifi-overlay")?.remove();
  if (!options.rust2d) { wifiTs(log); return; }
  void loadRustUi().then(ui => {
    // Schalter inzwischen aus oder Rust fehlt: das bisherige Fenster
    if (!ui?.open_wifi_setup || !options.rust2d) { wifiTs(log); return; }
    wifiRust(ui, log);
  });
}

/** WLAN-Fenster in Rust (Schalter „Rust“): Rust zeichnet nur, alles andere macht wifiRun wie bisher */
function wifiRust(ui: any, log: (s: string) => void) {
  const s = wifiStart();
  let push: ((json: string) => void) | null = null;
  ui.open_wifi_setup(JSON.stringify(s.tx), { bind: (cb: (json: string) => void) => { push = cb; } });
  const ov = document.getElementById("wifi-overlay");
  if (!ov) return;
  wifiRun(ov, s, m => push?.(JSON.stringify(m)), () => { push = null; ui.close_wifi_setup(); }, log);
}

/** bisheriges WLAN-Fenster (innerHTML) */
function wifiTs(log: (s: string) => void) {
  const s = wifiStart(), tx = s.tx;
  const ov = document.createElement("div");
  ov.id = "wifi-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box wifi-box" role="dialog">
      <h3>${esc(tx.title)}</h3>
      <div class="wifi-board">${esc(tx.board)}</div>
      <label class="dlg-row"><span>${esc(tx.bLabel)}</span>
        <select id="wifi-board-sel" data-tip="${esc(tx.bTip)}">
          ${tx.boards.map(b => `<option value="${b.value}" ${b.selected ? "selected" : ""}>${esc(b.label)}</option>`).join("")}
        </select></label>
      <div class="wifi-modes">
        <label><input type="radio" name="wifi-mode" value="sta" checked>${esc(tx.sta)}</label>
        <label><input type="radio" name="wifi-mode" value="ap">${esc(tx.ap)}</label>
      </div>
      <label class="dlg-row"><span>${esc(tx.ssid)}</span>
        <span class="wifi-pw"><input id="wifi-ssid" type="text" autocomplete="off" spellcheck="false"><button type="button" id="wifi-scan" class="btn-secondary" data-tip="${esc(tx.scanTip)}">📡</button></span></label>
      <div id="wifi-aps" class="wifi-aps" style="display:none;"></div>
      <label class="dlg-row"><span>${esc(tx.pw)}</span>
        <span class="wifi-pw"><input id="wifi-pw" type="password" autocomplete="new-password" spellcheck="false"><button type="button" id="wifi-eye" class="btn-secondary" data-tip="${esc(tx.showPw)}">👁</button></span></label>
      <div id="wifi-check" class="wifi-check"></div>
      <label class="dlg-row"><span>${esc(tx.name)}</span>
        <input id="wifi-name" type="text" autocomplete="off" spellcheck="false" maxlength="40" placeholder="${esc(tx.namePh)}" data-tip="${esc(tx.nameTip)}"></label>
      <div id="wifi-name-hint" class="wifi-note"></div>
      <div id="wifi-guide" class="wifi-guide" style="display:none;"></div>
      <label class="dlg-row" id="wifi-host-row" style="display:none;"><span>${esc(tx.host)}</span>
        <span class="wifi-pw"><input id="wifi-host" type="text" placeholder="192.168.4.1" spellcheck="false"><button type="button" id="wifi-ping" class="btn-secondary" data-tip="${esc(tx.pingTip)}">🔎</button></span></label>
      <div id="wifi-ping-res" class="wifi-note"></div>
      <details class="wifi-cmds"><summary>${esc(tx.cmds)}</summary><pre id="wifi-cmds"></pre></details>
      <div id="wifi-result" class="wifi-result"></div>
      <div class="dlg-buttons">
        <button id="wifi-cancel" class="btn-secondary" style="flex:1;">${esc(tx.cancel)}</button>
        <button id="wifi-send" class="btn-primary" style="flex:2;">${esc(tx.send)}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const q = <T extends HTMLElement = HTMLElement>(id: string) => ov.querySelector("#" + id) as T;
  // Bereiche mit Knöpfen nur neu schreiben, wenn sich etwas geändert hat (sonst geht ein Klick mitten im Neuzeichnen verloren)
  const last: Record<string, string> = {};
  const html = (id: string, h: string) => { if (last[id] !== h) { last[id] = h; q(id).innerHTML = h; } };
  const shown = (id: string, on: boolean) => { q(id).style.display = on ? "" : "none"; };
  const line = (c: Cls) => `<div class="${c.cls}">${esc(c.text)}</div>`;
  const paint = (m: WifiModel) => {
    html("wifi-check", (m.check.chips ? `<div class="wifi-chips">${m.check.chips.map(c => `<span class="${c.cls}">${esc(c.text)}</span>`).join("")}</div>` : "")
      + (m.check.line ? line(m.check.line) : "") + m.check.notes.map(n => `<div class="wifi-note">${esc(n)}</div>`).join(""));
    const nh = q("wifi-name-hint"); nh.className = m.hint.cls; nh.textContent = m.hint.text;
    shown("wifi-guide", m.guideShown);
    if (m.guide) {
      const g = m.guide;
      html("wifi-guide", `
      ${g.full ? `<b>${esc(g.title)}</b>` : ""}
      ${line(g.now)}
      ${g.full ? `<ol>${g.steps.map(x => `<li>${esc(x)}</li>`).join("")}</ol>` : ""}
      <div class="wifi-g-btns">
        <button type="button" id="wifi-ap-on" class="btn-secondary" data-tip="${esc(g.tip)}">${esc(g.btn)}</button>
      </div>`);
    }
    shown("wifi-host-row", m.hostRow);
    const pr = q("wifi-ping-res"); pr.className = m.ping.cls; pr.textContent = m.ping.text;
    q("wifi-cmds").textContent = m.cmds;
    q<HTMLButtonElement>("wifi-send").disabled = m.send;
    const sb = q<HTMLButtonElement>("wifi-scan"); sb.disabled = m.scanBusy; sb.style.display = m.scanShown ? "" : "none";
    shown("wifi-aps", m.apsShown);
    const a = m.aps;
    html("wifi-aps", a.busy ? `<div class="net-find-busy"><span class="net-spin"></span>${esc(a.busy)}</div>`
      : a.list.map(x => `<button type="button" class="wifi-ap" data-ssid="${esc(x.ssid)}">
            <span class="wifi-ap-bars" title="${esc(x.tip)}">${x.bars}</span>
            <span class="wifi-ap-name">${esc(x.ssid)}</span>
            <span class="wifi-ap-lock">${esc(x.lock)}</span></button>`).join("") + (a.note ? `<div class="wifi-note">${esc(a.note)}</div>` : ""));
    const r = m.result, res = q("wifi-result");
    res.className = r.cls;
    html("wifi-result", esc(r.text) + (r.btn ? `<button id="wifi-restart" class="btn-secondary">${esc(r.btn)}</button>` : "") + (r.join ? line(r.join) : ""));
  };
  wifiRun(ov, s, paint, () => ov.remove(), log);
}

/**
 * Bedienung des WLAN-Fensters – gleich für beide Fenster. Liest die Felder über ihre Kennung (Wert, Auswahl), hört auf
 * Eingaben und Klicks im Fenster und schickt den neuen Stand an paint. Senden, Suchen, Prüfen bleiben hier.
 */
function wifiRun(ov: HTMLElement, s: WifiStart, paint: (m: WifiModel) => void, closeView: () => void, log: (s: string) => void) {
  let { boardChoice, fw, mks } = s;
  const q = <T extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector("#" + id) as T;
  const m: WifiModel = {
    check: { chips: null, line: null, notes: [] }, hint: { cls: "wifi-note", text: "" }, guide: null, guideShown: false, hostRow: false,
    ping: { cls: "wifi-note", text: "" }, cmds: "", send: false, scanBusy: false, scanShown: true, apsShown: false,
    aps: { busy: "", list: [], note: "" }, result: { cls: "wifi-result", text: "", btn: "", join: null },
  };
  const show = () => paint(m);
  const close = closeView;
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  q("wifi-cancel").onclick = close;
  q("wifi-host").value = defaultHost();
  const oldHost = machine.info.host || "";
  // Standard-Namen ab Werk nicht vorbelegen (sonst würde „mks_grbl“ unbemerkt zu „mks-grbl“)
  q("wifi-name").value = oldHost && !isDefaultHost(oldHost) ? oldHost : "";

  // ---- Erst-Einrichtung über das eigene WLAN des Boards ----
  let apName = "";
  let state: BoardWifi | null = null;
  let stateAsked = false;
  const showGuide = async () => {
    if (tcpHost()) { m.guideShown = false; show(); return; }   // per WLAN verbunden: IP ist bekannt
    const name = apName || (fw === "grblhal" ? "" : "MKS_DLC");
    // Zustand des Boards: im Heimnetz (mit IP) oder eigenes WLAN an?
    const inHome = !!state && !!state.ip && !isApIp(state.ip) && state.mode !== "AP";
    const apOn = !!state && (state.mode === "AP" || isApIp(state.ip));
    const now: Cls = !state ? { cls: "wifi-g-now", text: t("wifi.g.reading") }
      : inHome ? { cls: "wifi-g-now warn", text: t("wifi.g.nowHome", { ip: state.ip }) }
      : apOn ? { cls: "wifi-g-now ok", text: t("wifi.g.nowAp", { ap: name }) }
      : { cls: "wifi-g-now", text: t("wifi.g.nowUnknown") };
    m.guide = {
      full: !inHome, title: t("wifi.g.title"), now,
      steps: [t("wifi.g.s1", { ap: name || "?" }), t("wifi.g.s2", { ip: BOARD_AP_IP }), t("wifi.g.s3")],
      btn: `📡 ${t("wifi.g.apOn")}`, tip: t("wifi.g.apOnTip"),
    };
    m.guideShown = true;
    show();
    // Zustand und Namen des Board-WLANs vom Board holen (einmal)
    if (!stateAsked && machine.connected && !tcpHost() && fw !== "grblhal") {
      stateAsked = true;
      state = await readBoardWifi(fw);
      if (state.apName) apName = state.apName;
      // Board ist schon in einem Netz: dessen IP vorschlagen (geht, wenn der Mac im selben Netz ist)
      if (state.ip && document.activeElement !== q("wifi-host")) q("wifi-host").value = state.ip;
      void showGuide();
      startWatch();
    }
  };
  const apOnClick = async () => {
    if (!window.confirm(t("wifi.g.apOnConfirm"))) return;
    const cmds = fw === "fluidnc" ? ["$WiFi/Mode=AP", "$Bye"] : fw === "grblhal" ? ["$73=2"]
      : mks ? ["[ESP110]AP", "$50=1", "[ESP444]RESTART"] : ["[ESP110]AP", "[ESP444]RESTART"];
    for (const c of cmds) { try { await sendAndWait(c, 3000, true); log(t("wifi.logSent", { line: c, via: "GRBL" })); } catch { /* Neustart */ } }
    log(t(fw === "grblhal" ? "wifi.g.apOnHal" : "wifi.g.apOnDone"));
    m.ping.text = t(fw === "grblhal" ? "wifi.g.apOnHal" : "wifi.g.apOnDone");
    show();
    // ab jetzt gilt die feste Adresse im WLAN des Boards
    state = { mode: "AP", ip: BOARD_AP_IP, apName };
    q("wifi-host").value = BOARD_AP_IP;
    void showGuide();
    startWatch();
  };

  // Adresse alle paar Sekunden prüfen – so sieht man sofort, wenn der Mac im richtigen WLAN ist
  let watch: ReturnType<typeof setInterval> | null = null;
  const startWatch = () => {
    if (watch) return;
    let busy = false;
    watch = setInterval(async () => {
      if (!document.body.contains(ov)) { if (watch) clearInterval(watch); watch = null; return; }
      if (busy || !m.hostRow) return;
      // nur solange das Board noch nicht antwortet, und nicht während gesendet wird
      if (m.ping.cls.split(" ").includes("wifi-ok") || m.send) return;
      const h = q("wifi-host").value.trim();
      if (!h) return;
      busy = true;
      await ping(h, true);
      busy = false;
    }, 4000);
  };

  /** Ist die Weboberfläche erreichbar? ([ESP800] = Firmware-Info, ändert nichts) */
  const ping = async (host: string, quiet = false): Promise<boolean> => {
    if (!quiet) { m.ping = { cls: "wifi-note", text: t("wifi.pinging", { ip: host }) }; show(); }
    try {
      await invoke<string>("esp_web_command", { host, command: "[ESP800]" });
      m.ping = { cls: "wifi-note wifi-ok", text: `✓ ${t("wifi.pingOk", { ip: host })}` };
      show();
      return true;
    } catch {
      m.ping = { cls: "wifi-note wifi-bad", text: `✗ ${t(isApIp(host) ? "wifi.pingFailAp" : "wifi.pingFail", { ip: host, ap: apName || "MKS_DLC" })}` };
      show();
      return false;
    }
  };
  q("wifi-ping").onclick = () => { const h = q("wifi-host").value.trim(); if (h) void ping(h); };
  q("wifi-eye").onclick = () => { const p = q("wifi-pw"); p.type = p.type === "password" ? "text" : "password"; };

  // ---- WLANs in der Nähe (sucht das Board selbst) ----
  const doScan = async () => {
    if (m.scanBusy) return;
    m.scanBusy = true;
    m.apsShown = true;
    m.aps = { busy: t("wifi.scanning"), list: [], note: "" };
    show();
    try {
      const aps = await scanBoardNetworks(() => !document.body.contains(ov), fw);
      m.aps = aps.length
        ? { busy: "", list: aps.map(a => ({ ssid: a.ssid, tip: `${a.signal} %`, bars: signalBars(a.signal), lock: a.secure ? "🔒" : t("wifi.open") })), note: t("wifi.scanHint") }
        : { busy: "", list: [], note: t("wifi.scanNone") };
    } catch (e) {
      const why = String((e as Error)?.message || "");
      const key = why === "hal-no-ip" ? "wifi.scanHalNoIp" : why === "hal-auth" ? "wifi.scanHalAuth" : why === "hal-web" ? "wifi.scanHalWeb" : "wifi.scanFailed";
      m.aps = { busy: "", list: [], note: t(key) };
    } finally {
      m.scanBusy = false;
      show();
    }
  };
  q("wifi-scan").onclick = doScan;

  const mode = () => (ov.querySelector<HTMLInputElement>("input[name=wifi-mode]:checked")?.value || "sta") as WifiMode;
  let plan: WifiPlan;

  const refresh = () => {
    const ssid = q("wifi-ssid").value, pw = q("wifi-pw").value, host = q("wifi-host").value.trim();
    // Weboberfläche zunächst als möglich annehmen, damit der Weg dorthin angezeigt wird
    const slug = hostSlug(q("wifi-name").value);
    const newHost = slug && slug !== oldHost && slug !== hostSlug(oldHost) ? slug : "";
    // grblHAL: Name im Heimnetz steht bei ESP32-Boards in $320, bei Ethernet-Boards in $300
    const halHostKey = machine.settings.has("$320") ? "$320" : machine.settings.has("$300") ? "$300" : "$320";
    plan = planWifi(fw, mode(), ssid, pw, true, machine.settings.get("$39") ?? null, mks, newHost, machine.settings.get("$70") ?? null, halHostKey);
    // nur umbenennen (ohne WLAN-Daten): nur den Namen schicken
    const nameOnly = !ssid && !!newHost && fw !== "none";
    if (nameOnly) plan = { route: "serial", lines: [hostLine(fw, newHost, halHostKey)], secret: [], restart: fw === "fluidnc" ? "$Bye" : fw === "esp32" ? "[ESP444]RESTART" : fw === "grblhal" ? "$REBOOT" : "", notes: ["wifi.note.nameOnly"], error: "" };
    m.hint = {
      cls: !slug && oldHost && isDefaultHost(oldHost) ? "wifi-note wifi-warn" : "wifi-note",
      text: slug
        ? (slug !== q("wifi-name").value.trim() ? t("wifi.nameAs", { h: slug }) + " " : "") + t("wifi.nameLocal", { h: slug })
        : (oldHost && isDefaultHost(oldHost) ? t("wifi.nameDefault", { h: oldHost }) : ""),
    };
    const r = analyze(ssid + pw);
    const chips: Cls[] = [];
    if (r.realtime.length) chips.push({ cls: "wifi-chip warn", text: `${r.realtime.join(" ")} – ${t("wifi.c.realtime")}` });
    if (r.nonAscii.length) chips.push({ cls: "wifi-chip warn", text: `${r.nonAscii.join(" ")} – ${t("wifi.c.nonAscii")}` });
    if (r.comment.length) chips.push({ cls: "wifi-chip", text: `${r.comment.join(" ")} – ${t("wifi.c.comment")}` });
    if (r.space) chips.push({ cls: "wifi-chip", text: `␣ – ${t("wifi.c.space")}` });
    const okLine: Cls = plan.error
      ? { cls: "wifi-bad", text: `✗ ${t(plan.error)}` }
      : { cls: "wifi-ok", text: `✓ ${t(plan.route === "web" ? "wifi.route.web" : "wifi.route.serial")}` };
    m.check = {
      chips: ssid || pw ? (chips.length ? chips : [{ cls: "wifi-chip ok", text: t("wifi.c.allOk") }]) : null,
      line: ssid ? okLine : null,
      notes: plan.notes.map(n => t(n)),
    };
    const web = plan.route === "web" && !plan.error;
    m.hostRow = web;
    if (web && !m.guideShown && !tcpHost()) void showGuide();
    if (!web) { m.guideShown = false; m.ping.text = ""; }
    m.cmds = plan.lines.map((l, i) => plan.secret.includes(i) ? l.replace(/(Password=|\]|=)(.*)$/, (_m, a) => a + "••••••••") : l).join("\n")
      + (plan.route === "web" ? `\n(→ http://${host || "IP"}/command?plain=…)` : "");
    const needHost = plan.route === "web" && !host;
    m.send = !!plan.error || (!ssid && !nameOnly) || needHost || fw === "none";
    show();
  };
  q<HTMLSelectElement>("wifi-board-sel").addEventListener("change", () => {
    boardChoice = q<HTMLSelectElement>("wifi-board-sel").value as WifiBoard;
    try { localStorage.setItem(KEY_BOARD, boardChoice); } catch { /* egal */ }
    if (machine.connected) ({ fw, mks } = resolveBoard(boardChoice));
    refresh();
  });
  ov.addEventListener("input", e => {
    const el = e.target as HTMLElement;
    if (el.tagName !== "INPUT") return;
    if (el.id === "wifi-host") { m.ping = { cls: "wifi-note", text: "" }; }
    refresh();
  });
  ov.querySelectorAll<HTMLInputElement>("input[name=wifi-mode]").forEach(i => i.addEventListener("change", () => {
    if (mode() === "ap") m.apsShown = false;
    m.scanShown = mode() === "sta";
    refresh();
  }));

  // ---- Senden ----
  let restartFor: { route: string; restart: string; host: string } | null = null;
  const send = async () => {
    refresh();
    if (plan.error) return;
    m.send = true;
    m.result = { cls: "wifi-result", text: t("wifi.sending"), btn: "", join: null };
    show();
    const host = q("wifi-host").value.trim();
    let switched = false;
    try {
      if (plan.route === "web") {
        try { localStorage.setItem(KEY_HOST, host); } catch { /* egal */ }
        // erst prüfen, ob das Board dort überhaupt antwortet – sonst klare Meldung statt Netzwerkfehler
        if (!(await ping(host))) { m.result.text = ""; m.send = false; show(); return; }
        for (let i = 0; i < plan.lines.length; i++) {
          const shown = plan.secret.includes(i) ? t("wifi.logSecret") : plan.lines[i];
          try {
            await invoke<string>("esp_web_command", { host, command: plan.lines[i] });
          } catch (e) {
            // Board hat beim Umschalten sein eigenes WLAN abgeschaltet -> keine Antwort mehr: das ist gut so
            if (plan.switchLast && i === plan.lines.length - 1 && !String(e).startsWith("http-")) {
              log(t("wifi.logSent", { line: shown, via: "Web" }));
              switched = true;
              break;
            }
            throw new Error(t("wifi.err.webRejected", { line: shown, e: String(e) }));
          }
          log(t("wifi.logSent", { line: shown, via: "Web" }));
        }
      } else {
        for (let i = 0; i < plan.lines.length; i++) {
          const a = await sendAndWait(plan.lines[i], 6000, true);   // quiet: Passwort nicht in die Konsole
          log(t("wifi.logSent", { line: plan.secret.includes(i) ? t("wifi.logSecret") : plan.lines[i], via: "GRBL" }));
          if (!a.ok && plan.switchLast && i === plan.lines.length - 1 && !(a.code !== undefined && a.code > 0)) { switched = true; break; }
          if (!a.ok) throw new Error(t("wifi.err.rejected", { line: plan.secret.includes(i) ? t("wifi.logSecret") : plan.lines[i], e: String(a.code ?? "") }));
        }
      }
      if (plan.switchLast) {
        // MKS: wechselt sofort, kein Neustart nötig
        const ssid = q("wifi-ssid").value;
        m.result = { cls: "wifi-result ok", text: `✓ ${t(mode() === "sta" ? (switched ? "wifi.switchedNoAnswer" : "wifi.switched") : "wifi.switchedAp", { ssid })}`, btn: "", join: null };
        show();
        if (mode() === "sta" && machine.connected && !tcpHost()) {
          // per USB nachsehen, ob das Board drin ist und welche IP es bekommen hat
          m.result.join = { cls: "wifi-note", text: t("wifi.checkingJoin") };
          show();
          let found = "";
          for (let n = 0; n < 6 && !found && document.body.contains(ov); n++) {
            await new Promise(r => setTimeout(r, 2500));
            const st = parseWifiInfo(await ask("$I"));
            if (st && st.mode === "STA" && st.ip && !isApIp(st.ip)) found = st.ip;
          }
          m.result.join = found ? { cls: "wifi-note wifi-ok", text: `✓ ${t("wifi.joinedAt", { ssid, ip: found })}` } : { cls: "wifi-note wifi-bad", text: `✗ ${t("wifi.joinFailed", { ssid })}` };
          show();
          if (found) { try { localStorage.setItem(KEY_HOST, found); } catch { /* egal */ } log(t("wifi.joinedAt", { ssid, ip: found })); }
        }
        return;
      }
      restartFor = plan.restart ? { route: plan.route, restart: plan.restart, host } : null;
      m.result = plan.restart
        ? { cls: "wifi-result ok", text: `✓ ${t("wifi.done")} `, btn: `↻ ${t("wifi.restart")}`, join: null }
        : { cls: "wifi-result ok", text: `✓ ${t("wifi.done")} ${t("wifi.powerCycle")}`, btn: "", join: null };
      show();
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      const k = "cam.ipErr." + msg;
      m.result = { cls: "wifi-result bad", text: `✗ ${t("wifi.failed", { e: t(k) !== k ? t(k) : msg })}`, btn: "", join: null };
      m.send = false;
      show();
    }
  };
  const restart = async () => {
    const r = restartFor;
    if (!r || !window.confirm(t("wifi.restartConfirm"))) return;
    try {
      if (r.route === "web") await invoke<string>("esp_web_command", { host: r.host, command: r.restart });
      else await sendAndWait(r.restart, 3000, true);
    } catch { /* Board startet neu – Verbindung bricht ab */ }
    log(t("wifi.restarted"));
    close();
  };
  q("wifi-send").onclick = () => void send();
  // Knöpfe, die neu gezeichnet werden (WLAN aus der Liste, eigenes WLAN an, Neustart): Klick über das Fenster
  ov.addEventListener("click", e => {
    const el = e.target as HTMLElement;
    const ap = el.closest<HTMLElement>("#wifi-aps .wifi-ap");
    if (ap) {
      q("wifi-ssid").value = ap.dataset.ssid!;
      m.apsShown = false;
      refresh();
      q("wifi-pw").focus();
      return;
    }
    if (el.closest("#wifi-ap-on")) { void apOnClick(); return; }
    if (el.closest("#wifi-restart")) void restart();
  });

  refresh();
  setTimeout(() => q("wifi-ssid").focus(), 0);
  // Board mit WLAN: gleich nach Netzen suchen (nur für „In mein Heimnetz“ sinnvoll)
  if (fw !== "none") void doScan();
}
