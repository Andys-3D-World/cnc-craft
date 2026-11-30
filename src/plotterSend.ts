/**
 * PLOTTER SENDING – the HPGL file straight to a cutting plotter on a USB/serial port (src-tauri/src/plotsend.rs).
 *
 * Starts only with the button and a yes in the question before. Stop (the plotter section and the Stop button in the
 * job bar) ends the sending after the current small piece; then Rust sends only `PU;` (knife up). What the plotter
 * already has in its own memory it still cuts – that needs the pause key on the plotter. This is not an emergency stop.
 * Only in the app. NOT tried on a real plotter yet.
 */
import { t } from "./i18n/i18n";
import { cleanSend, type SendSettings } from "./plotterCore";

const KEY = "cnc_craft_plotter_send";
export const PLOTTER_SEND_EVENT = "cnc-plotter-send";

export interface SendState {
  sending: boolean;
  sent: number;
  total: number;
  waiting: boolean;
  port: string;
}

export const sendState: SendState = { sending: false, sent: 0, total: 0, waiting: false, port: "" };

export let sendSettings: SendSettings = loadSend();

function loadSend(): SendSettings {
  try { return cleanSend(JSON.parse(localStorage.getItem(KEY) || "null")); } catch { return cleanSend(null); }
}

export function setSendSettings(p: Partial<SendSettings>) {
  sendSettings = cleanSend({ ...sendSettings, ...p });
  try { localStorage.setItem(KEY, JSON.stringify(sendSettings)); } catch { /* not saved */ }
}

const inApp = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

let listening = false;
let log: (s: string) => void = () => {};

function changed() {
  window.dispatchEvent(new Event(PLOTTER_SEND_EVENT));
}

/** Rust's events: progress and the end of the sending */
async function listenOnce() {
  if (listening || !inApp()) return;
  listening = true;
  const { listen } = await import("@tauri-apps/api/event");
  await listen<any>("plotter-send", (e) => {
    const p = e.payload || {};
    if (typeof p.sent === "number") {
      sendState.sent = p.sent; sendState.total = p.total; sendState.waiting = !!p.waiting;
      changed();
      return;
    }
    sendState.sending = false;
    sendState.waiting = false;
    if (p.done) log(t("plt.send.done"));
    else if (p.stopped) log(t(p.penUp ? "plt.send.stopped" : "plt.send.stoppedNoPu"));
    else if (p.error) log(sendErrorText(p.error));
    changed();
  });
}

/** At start: where messages go, and listen to Rust's events */
export function initPlotterSend(logFn: (s: string) => void) {
  log = logFn;
  void listenOnce();
}

/** Rust's refusal as text for the user */
export function sendErrorText(e: unknown): string {
  const s = String(e);
  if (s.includes("already-connected")) return t("plt.send.portUsed");
  if (s.includes("plotter-busy")) return t("plt.send.busy");
  if (s.includes("usb-notfound")) return t("plt.send.usbNotFound");
  if (s.includes("usb-access")) return t("plt.send.usbAccess");
  if (s.includes("usb-busy")) return t("plt.send.usbBusy");
  if (s.includes("usb-noprinter")) return t("plt.send.usbNoPrinter");
  if (s.includes("takes no more data")) return t("plt.send.usbStuck");
  return t("plt.send.error", { e: s });
}

/** A plotter that shows up as a USB printer (no serial port), e.g. the VEVOR cutter */
export interface UsbPlotter { id: string; vid: number; pid: number; product: string }

export const isUsbPort = (port: string) => port.startsWith("usb:");

/** USB printers Rust finds (empty outside the app) */
export async function listUsbPlotters(): Promise<UsbPlotter[]> {
  if (!inApp()) return [];
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    return await invoke<UsbPlotter[]>("plotter_usb_list");
  } catch { return []; }
}

/** Start sending (the caller has asked the user before). Returns an error text or null. */
export async function startSend(text: string): Promise<string | null> {
  if (!inApp()) return t("plt.onlyApp");
  if (sendState.sending) return t("plt.send.busy");
  const s = sendSettings;
  if (!s.port) return t("plt.send.noPort");
  await listenOnce();
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    Object.assign(sendState, { sending: true, sent: 0, total: text.length, waiting: false, port: s.port });
    changed();
    await invoke("plotter_send", { port: s.port, baud: s.baud, flow: s.flow, text });
    log(t("plt.send.started", { port: s.port, n: text.length }));
    return null;
  } catch (e) {
    sendState.sending = false;
    changed();
    return sendErrorText(e);
  }
}

/** Stop sending – does nothing harmful when nothing is being sent. Called by the Stop button of the job bar too. */
export function stopSend() {
  if (!inApp()) return;
  void import("@tauri-apps/api/core").then(({ invoke }) => invoke<boolean>("plotter_send_stop")).then(busy => {
    if (busy) log(t("plt.send.stopping"));
  }).catch(() => { /* nothing to stop */ });
}
