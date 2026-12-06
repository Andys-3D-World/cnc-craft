/**
 * SMARTE WERKSTATT (Reiter "Maschine"): Absaugung, Kompressor … mit dem Job ein- und ausschalten
 *
 * Geräte an smarten Steckdosen (Shelly, Tasmota, Home Assistant …) per HTTP oder MQTT.
 * Job startet → „Ein“, Job endet (fertig/abgebrochen/getrennt) → nach dem Nachlauf „Aus“.
 * Das Schalten selbst macht Rust (workshop.rs) in eigenen Threads – Fehler stören den Job nie,
 * sie erscheinen nur in der Konsole. Passwörter/Schlüssel stehen nie in der Konsole.
 * Gespeichert unter cnc_craft_workshop_devices (wird über settingsStore.ts mitgesichert).
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, T, tip, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { panelHtml, WS_PRESET_KEYS } from "./panelTpl";

const KEY = "cnc_craft_workshop_devices";

export interface WorkshopDevice {
  id: string;
  name: string;
  kind: "http" | "mqtt";
  enabled: boolean;
  delay: number;          // Nachlauf nach dem Job (s)
  method: string;         // GET / POST / PUT
  onUrl: string; onBody: string; offUrl: string; offBody: string;
  token: string;          // optional „Bearer“-Schlüssel (Home Assistant)
  host: string; port: number; user: string; password: string;
  topic: string; onPayload: string; offPayload: string;
}

/** Vorlagen: füllen die Felder vor („IP“ durch die Adresse der Steckdose ersetzen) */
const PRESETS: Record<string, Partial<WorkshopDevice>> = {
  shelly1: { kind: "http", method: "GET", onUrl: "http://IP/relay/0?turn=on", offUrl: "http://IP/relay/0?turn=off" },
  shelly2: { kind: "http", method: "GET", onUrl: "http://IP/rpc/Switch.Set?id=0&on=true", offUrl: "http://IP/rpc/Switch.Set?id=0&on=false" },
  tasmota: { kind: "http", method: "GET", onUrl: "http://IP/cm?cmnd=Power%20On", offUrl: "http://IP/cm?cmnd=Power%20Off" },
  tasmotaMqtt: { kind: "mqtt", host: "IP", port: 1883, topic: "cmnd/tasmota/POWER", onPayload: "ON", offPayload: "OFF" },
  haWebhook: { kind: "http", method: "POST", onUrl: "http://homeassistant.local:8123/api/webhook/cnc_on", offUrl: "http://homeassistant.local:8123/api/webhook/cnc_off" },
  http: { kind: "http", method: "GET" },
  mqtt: { kind: "mqtt", port: 1883 },
};

function blank(): WorkshopDevice {
  return {
    id: "d" + Date.now().toString(36) + Math.floor(Math.random() * 1000), name: "", kind: "http", enabled: true, delay: 30,
    method: "GET", onUrl: "", onBody: "", offUrl: "", offBody: "", token: "",
    host: "", port: 1883, user: "", password: "", topic: "", onPayload: "ON", offPayload: "OFF",
  };
}

let devices: WorkshopDevice[] = [];
let log: (s: string) => void = () => {};

function esc(s: string): string {
  return String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
}

function load(): WorkshopDevice[] {
  try {
    const arr = JSON.parse(localStorage.getItem(KEY) || "[]");
    if (Array.isArray(arr)) return arr.filter(d => d && typeof d === "object").map(d => ({ ...blank(), ...d, kind: d.kind === "mqtt" ? "mqtt" : "http" }));
  } catch { /* kaputt */ }
  return [];
}

/** Speichern und an Rust geben (der schaltet beim nächsten Job mit diesem Stand) */
function save() {
  try { localStorage.setItem(KEY, JSON.stringify(devices)); } catch { /* gesperrt */ }
  void push();
}

async function push() {
  try { await invoke("workshop_set_devices", { devices }); } catch { /* im Browser ohne Tauri */ }
}

/** Fehler aus Rust lesbar machen (bekannte Kürzel übersetzt) */
function errText(e: unknown): string {
  const k = "ws.err." + String(e);
  return t(k) !== k ? t(k) : String(e);
}

function label(d: Pick<WorkshopDevice, "name">): string {
  return d.name.trim() || t("ws.unnamed");
}

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts – Rust kennt die Vorlagen-Liste von dort;
// weicht PRESETS hier davon ab, baut es weiter die Fassung hier
export function workshopPanelHtml(): string {
  if (Object.keys(PRESETS).join() === WS_PRESET_KEYS.join()) return panelHtml("workshopPanel", t);
  const opt = (k: string) => `<option value="${k}" data-i18n="ws.preset.${k}">${esc(t("ws.preset." + k))}</option>`;
  return `
    <div class="menu-section-unified" id="ws-section">
      <h3 class="menu-trigger">${T("ws.title")}</h3>
      <div class="menu-body rp-box">
        <div class="tool-scope">${T("ws.intro")}</div>
        <div id="ws-list" class="ws-list"></div>
        <div class="ws-add">
          <select id="ws-preset" ${tip("ws.presetTip")}>${Object.keys(PRESETS).map(opt).join("")}</select>
          <button id="ws-add" class="btn-secondary btn-compact">＋ ${T("ws.add")}</button>
        </div>
      </div>
    </div>`;
}

const FIELDS: (keyof WorkshopDevice)[] = ["onUrl", "onBody", "offUrl", "offBody", "token", "host", "port", "user", "password", "topic", "onPayload", "offPayload", "delay"];

/** Liste zeichnet Rust (src-ui/wsw.rs); Klicks und Eingaben werden unten in initWorkshopPanel gelesen */
function render() {
  const list = document.getElementById("ws-list");
  if (!list) return;
  void loadRustUi().then(ui => {
    const texts = Object.fromEntries(keysWithPrefix("ws.").map(k => [k, t(k)]));
    // Felder als Text; nur in die Felder, nie in die Konsole
    const data = devices.map(d => ({ name: d.name, kind: d.kind, enabled: d.enabled, method: d.method,
      f: Object.fromEntries(FIELDS.map(k => [k, String(d[k] ?? "")])) }));
    ui!.mount_ws_list(list, JSON.stringify(texts), JSON.stringify(data));
  });
}

function readField(el: HTMLInputElement | HTMLSelectElement, d: WorkshopDevice): boolean {
  const k = el.dataset.k as keyof WorkshopDevice;
  if (!k) return false;
  const rec = d as unknown as Record<string, unknown>;
  if (k === "enabled") rec[k] = (el as HTMLInputElement).checked;
  else if (k === "delay") rec[k] = Math.max(0, Math.min(3600, Number(el.value) || 0));
  else if (k === "port") rec[k] = Math.max(1, Math.min(65535, Math.round(Number(el.value) || 1883)));
  else rec[k] = el.value;
  // Felder ändern sich (HTTP ↔ MQTT, Text nur bei POST/PUT) → neu zeichnen
  return k === "kind" || k === "method" || k === "enabled";
}

async function test(d: WorkshopDevice, on: boolean) {
  const name = label(d);
  try {
    await invoke("workshop_test", { device: d, on });
    log(t(on ? "ws.log.testOn" : "ws.log.testOff", { name }));
  } catch (e) {
    log(t("ws.log.fail", { name, e: errText(e) }));
  }
}

export function initWorkshopPanel(appendToConsole: (s: string) => void) {
  log = appendToConsole;
  devices = load();
  render();
  void push();

  const list = document.getElementById("ws-list");
  list?.addEventListener("change", (e) => {
    const el = e.target as HTMLInputElement | HTMLSelectElement;
    const box = el.closest<HTMLElement>(".ws-dev");
    const d = box ? devices[Number(box.dataset.i)] : undefined;
    if (!d) return;
    const again = readField(el, d);
    save();
    if (again) render();
  });
  list?.addEventListener("click", (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLButtonElement>("button[data-act]");
    const box = btn?.closest<HTMLElement>(".ws-dev");
    if (!btn || !box) return;
    const i = Number(box.dataset.i);
    const d = devices[i];
    if (!d) return;
    // noch nicht übernommene Eingaben (ohne „change“) zuerst lesen
    box.querySelectorAll<HTMLInputElement>("input[data-k]").forEach(el => readField(el, d));
    if (btn.dataset.act === "del") {
      if (!confirm(t("ws.delConfirm", { name: label(d) }))) return;
      devices.splice(i, 1);
      save();
      render();
    } else {
      save();
      btn.disabled = true;
      void test(d, btn.dataset.act === "on").finally(() => { btn.disabled = false; });
    }
  });
  document.getElementById("ws-add")?.addEventListener("click", () => {
    const key = (document.getElementById("ws-preset") as HTMLSelectElement | null)?.value || "http";
    const d = { ...blank(), ...(PRESETS[key] || {}) };
    d.name = t("ws.preset." + key);
    devices.push(d);
    save();
    render();
  });

  // Ergebnisse aus Rust (Job-Start/-Ende) in die Konsole – nur Name und Fehlertext, nie Adressen/Passwörter
  try {
    void listen("workshop-action", (ev: any) => {
      const p = ev.payload || {};
      const name = String(p.name || "").trim() || t("ws.unnamed");
      if (p.error) log(t("ws.log.fail", { name, e: errText(p.error) }));
      else log(t(p.on ? "ws.log.on" : "ws.log.off", { name }));
    }).catch(() => { /* im Browser-Test ohne Tauri */ });
  } catch { /* im Browser-Test ohne Tauri */ }
}
