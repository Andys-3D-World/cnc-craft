// Listen beim Verbinden: 📡-Suche, Port-Auswahl (seriell, K40), Maschinen-Plätze mit „Alle stoppen“. Sie kommen jetzt
// samt Beschriftung aus Rust (src-wasm/connlist.rs). Muss genau das geben, was die *Ts-Fassungen in src/ui/connListHtml.ts
// geben – und die wiederum das, was connection.ts vorher selbst gebaut hat (ORIG unten, wörtlich von dort übernommen).
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { isDefaultHostTs as isDefaultHost } from "../src/wifiCodec.ts";
import {
  chipHint as chipHintNew, k40OptsHtml, k40OptsTs, netFindHtml, netFindTs, portOptsHtml, portOptsTs, slotsHtml, slotsTs, slotStateClass,
  type NetDev, type SlotIn, type Tr,
} from "../src/ui/connListHtml.ts";

let seed = 23;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: readonly T[]): T => a[Math.floor(rnd() * a.length)];
const ODD = ["", "mks_grbl", "Werkstatt", "FluidNC", `a"b<c>&d`, "it's", "😀", "<script>", "esp32-abc"];
const NET = "__net__";

/** wie t() in mm: Vorlage, dann jedes {name} ersetzen */
function translators(): Tr[] {
  const dir = new URL("../src/i18n/lang/", import.meta.url);
  const langs = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);
  assert.equal(langs.length, 7);
  const fill = (s: string, p?: Record<string, string | number>) => { if (p) for (const [k, v] of Object.entries(p)) s = s.split(`{${k}}`).join(String(v)); return s; };
  const trs: Tr[] = langs.map(d => (k, p) => fill(d[k] ?? k, p));
  for (let i = 0; i < 5; i++) {
    const m = new Map<string, string>();
    trs.push((k, p) => { if (!m.has(k)) m.set(k, pick(["&", "<b>x</b>", "\"q\"", "it's", k, "", "{n} von {net}", "Nr. {n}"])); return fill(m.get(k)!, p); });
  }
  return trs;
}

// ---- ORIG: so hat connection.ts die Listen bis jetzt gebaut (die Eingaben als Werte statt aus dem Fenster)
function escHtmlO(s: string): string {
  return String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
}
function netFindOrig(t: Tr, own: string, devs: NetDev[], slots: { connected: boolean; port: string }[]) {
  const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
  const machineSlots = () => slots;
  const r = { own };
  const net = r.own ? r.own.replace(/\.\d+$/, ".x") : "";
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
  const busyLabel = (d: NetDev) => {
    const i = machineSlots().findIndex(m => m.connected && m.port.includes(d.ip));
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
type RawPort = { name: string; chip?: string; product?: string };
function portsOrig(t: Tr, ruida: boolean, net: boolean, ports: RawPort[]) {
  const escHtml = escHtmlO;
  const chipHint = (p: RawPort): string => {
    switch (p.chip) {
      case "CH340": case "CH341": return t("m.hint.ch340");
      case "CH9102": case "CH343": case "CP210x": return t("m.hint.esp32");
      case "ESP32-S3/C3 USB": case "ESP32 USB": return t("m.hint.esp32s3");
      case "Arduino": return t("m.hint.arduino");
      case "STM32 USB": return t("m.hint.stm32");
      case "FTDI": return t("m.hint.ftdi");
      default: return "";
    }
  };
  const list = ports.map(p => {
    const extra = [p.chip, p.product].filter(Boolean).join(" · ");
    const hint = ruida ? "" : chipHint(p);
    return `<option value="${escHtml(p.name)}" title="${escHtml(hint)}">${ruida ? "🔌 USB: " : ""}${escHtml(p.name)}${extra ? " – " + escHtml(extra) : ""}${hint ? " (" + escHtml(hint) + ")" : ""}</option>`;
  }).join("");
  const none = ruida ? `<option value="" disabled>🔌 USB: ${escHtml(t("m.ruidaUsbNone"))}</option>` : `<option value="">${t("m.noPorts")}</option>`;
  return (net ? `<option value="${NET}">🌐 ${t("m.ruidaNet")}</option>` : "") + (list || none);
}
function k40Orig(t: Tr, n: number) {
  return n
    ? Array.from({ length: n }, (_, i) => `<option value="k40:${i}">🔌 ${t("m.k40Usb")}${n > 1 ? " " + (i + 1) : ""}</option>`).join("")
    : `<option value="k40:0">🔌 ${t("m.k40Usb")} – ${t("m.k40NotFound")}</option>`;
}
function slotsOrig(t: Tr, slots: SlotIn[], connected: boolean) {
  const escHtml = escHtmlO;
  const MODE_ICON: Record<string, string> = { mill: "🛠️", laser: "🔦", plasma: "🔥" };
  const shortPort = (p: string) => p.replace(/^tcp:\/\//, "").replace(/^\/dev\/(cu\.|tty\.?)?/, "");
  const n = slots.filter(s => s.connected).length;
  const rows = slots.map((s, i) => {
    const st = s.connected ? (s.state || "Idle") : "Offline";
    const pct = s.job.total ? Math.round((s.job.acked / s.job.total) * 100) : 0;
    const sub = s.connected ? [s.info.host || s.info.name || s.firmware, shortPort(s.port)].filter(Boolean).join(" · ") : t("ms.notConnected");
    return `<button type="button" class="m-slot${s.active ? " active" : ""}" data-id="${escHtml(s.id)}" data-tip="${escHtml(t("ms.selectTip"))}">
          <span class="m-slot-dot ${slotStateClass(st)}"></span>
          <span class="m-slot-text"><b>${MODE_ICON[s.mode] || ""} ${escHtml(t("ms.machineN", { n: i + 1 }))} · ${escHtml(t("mode." + s.mode))}</b>
            <small>${escHtml(sub)}</small></span>
          ${s.job.active ? `<span class="m-slot-job">${pct} %${s.job.paused ? " ⏸" : ""}</span>` : ""}
        </button>`;
  }).join("");
  return `<div class="m-slots-title">${escHtml(t("ms.title"))}</div>${rows}
      <div class="m-slots-btns">
        ${connected ? `<button type="button" id="m-slot-add" class="btn-secondary btn-compact">➕ ${escHtml(t("ms.add"))}</button>` : ""}
        ${n >= 2 ? `<button type="button" id="m-stop-all" class="btn-secondary btn-compact btn-danger-outline" data-tip="${escHtml(t("ms.stopAllTip"))}">⛔ ${escHtml(t("ms.stopAll"))}</button>` : ""}
      </div>`;
}

test("connection lists from Rust equal the old ones from connection.ts", () => {
  const trs = translators();
  for (let i = 0; i < 2000; i++) {
    const t = trs[i % trs.length];
    // 📡-Suche
    const devs: NetDev[] = Array.from({ length: Math.floor(rnd() * 5) }, () => ({
      ip: pick(["192.168.1.50", "192.168.1.51", "10.0.0.7", `1"2`, ""]), port: pick([23, 80, 8080, 8780, 81, 0]), kind: pick(["grbl", "grbl", "connected", "open"]),
      host: pick([undefined, ...ODD]), firmware: pick([undefined, "", "grblHAL 1.1f", "Grbl <1.1h>"]), name: pick([undefined, "", "MKS DLC32"]),
    }));
    const slots = Array.from({ length: Math.floor(rnd() * 3) }, () => ({ connected: rnd() < 0.6, port: pick(["tcp://192.168.1.50:23", "/dev/cu.usb", "tcp://10.0.0.7:8080"]) }));
    const own = pick(["", "192.168.1.23", "10.0.0.5", "fe80::1", "a.b"]);
    const want = netFindOrig(t, own, devs, slots);
    const nf = { own, devs, slots };
    assert.equal(netFindTs(t, nf), want);
    assert.equal(netFindHtml(t, nf), want);
    const tx = (keys: string[]) => Object.fromEntries(keys.map(k => [k, t(k)]));
    assert.equal(rustNow<{ html: string }>("net_find", { ...nf, tx: tx(["net.foundIn", "net.found", "upd.close", "net.none", "net.dupHint", "net.grblUnknown",
      "net.connectedShort", "net.openPort", "net.connectedAs", "net.use"]) })?.html, want);
    // Ports
    const ruida = rnd() < 0.3, withNet = rnd() < 0.5;
    const ports: RawPort[] = Array.from({ length: Math.floor(rnd() * 4) }, () => ({
      name: pick(["/dev/cu.usbserial-110", "COM3", `<evil" name>`, "it's"]), chip: pick([undefined, "", "CH340", "FTDI", "CP210x", "ESP32 USB", "STM32 USB", "Arduino", "x"]),
      product: pick([undefined, "", "USB Serial", "A&B"]),
    }));
    const wantP = portsOrig(t, ruida, withNet, ports);
    const po = { ruida, net: withNet, netVal: NET, ports };
    assert.equal(portOptsTs(t, po), wantP);
    assert.equal(portOptsHtml(t, po), wantP);
    assert.equal(rustNow<{ html: string }>("port_opts", { ...po, tx: tx(["m.ruidaNet", "m.ruidaUsbNone", "m.noPorts", "m.hint.ch340", "m.hint.esp32",
      "m.hint.esp32s3", "m.hint.arduino", "m.hint.stm32", "m.hint.ftdi"]) })?.html, wantP);
    const n = pick([0, 1, 2, 3]);
    assert.equal(k40OptsTs(t, n), k40Orig(t, n));
    assert.equal(k40OptsHtml(t, n), k40Orig(t, n));
    // Maschinen-Plätze
    const sl: SlotIn[] = Array.from({ length: 1 + Math.floor(rnd() * 4) }, (_, j) => ({
      id: pick(["m1", "m2", `x"${j}`, "a'b"]), active: rnd() < 0.4, connected: rnd() < 0.7, state: pick(["", "Idle", "Run", "Jog", "Hold:0", "Hold", "Alarm", "Door", "Sleep"]),
      mode: pick(["mill", "laser", "plasma", "plotter"]), port: pick(["", "/dev/cu.usbserial-1", "/dev/ttyUSB0", "/dev/tty.x", "tcp://192.168.1.5:23", "COM4"]),
      firmware: pick(["", "Grbl 1.1h", "<fw>"]), info: { host: pick([undefined, "", "werkstatt"]), name: pick([undefined, "", "MKS DLC32"]) },
      job: { active: rnd() < 0.5, acked: Math.floor(rnd() * 1000), total: pick([0, 3, 999, 1000, 7]), paused: rnd() < 0.3 },
    }));
    const canAdd = rnd() < 0.5;
    const wantS = slotsOrig(t, sl, canAdd);
    assert.equal(slotsTs(t, { slots: sl, canAdd }), wantS);
    assert.equal(slotsHtml(t, { slots: sl, canAdd }), wantS);
    assert.equal(rustNow<{ html: string }>("m_slots", { slots: sl, canAdd, tx: tx(["ms.title", "ms.selectTip", "ms.notConnected", "ms.machineN", "ms.add",
      "ms.stopAll", "ms.stopAllTip", ...sl.map(x => "mode." + x.mode)]) })?.html, wantS);
    assert.equal(wantS.includes('id="m-stop-all"'), sl.filter(s => s.connected).length >= 2);
  }
});

test("lists really come from Rust; stop all stays when Rust does not answer properly", () => {
  const t: Tr = k => k;
  const s = (connected: boolean): SlotIn => ({ id: "a", active: false, connected, state: "Run", mode: "laser", port: "", firmware: "", info: {},
    job: { active: false, acked: 0, total: 0, paused: false } });
  const tx = { "ms.stopAll": "Stop" };
  const direct = rustNow<{ html: string }>("m_slots", { slots: [s(true), s(true)], canAdd: false, tx });
  assert.equal(direct?.html, slotsTs(k => (tx as any)[k] ?? k, { slots: [s(true), s(true)], canAdd: false }));
  assert.ok(direct?.html.includes('<button type="button" id="m-stop-all"'));
  assert.ok(rustNow<{ html: string }>("net_find", { own: "", devs: [], slots: [], tx: {} })?.html.includes("net-find-none"));
  assert.equal(chipHintNew(t, "FTDI"), "m.hint.ftdi");
  // kaputte Werte (NaN geht nicht durch JSON): das Fenster baut selbst, der Knopf bleibt
  const odd = { slots: [s(true), { ...s(true), job: { active: true, acked: NaN, total: 2, paused: false } }], canAdd: false };
  assert.equal(slotsHtml(t, odd), slotsTs(t, odd));
  assert.ok(slotsHtml(t, odd).includes('id="m-stop-all"'));
  // Rust allein: unbekannte Werte geben einen Fehler statt einer Liste ohne Knopf
  assert.equal(rustNow("m_slots", { slots: [s(true), { id: 5 }], canAdd: false, tx: {} }), null);
});
