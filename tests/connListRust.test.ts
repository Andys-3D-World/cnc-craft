// Listen beim Verbinden: 📡-Suche, Port-Auswahl (seriell, K40), Maschinen-Plätze mit „Alle stoppen“. Ihr HTML kommt
// jetzt aus Rust (src-wasm/connlist.rs). Muss genau das geben, was die *Ts-Fassungen in src/ui/connListHtml.ts geben –
// und die wiederum das, was connection.ts vorher selbst gebaut hat (ORIG unten, wörtlich von dort übernommen).
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import {
  k40OptsHtml, k40OptsTs, netFindHtml, netFindTs, portOptsHtml, portOptsTs, slotsHtml, slotsTs, slotStateClass,
  type NetDev, type SlotRow,
} from "../src/ui/connListHtml.ts";

let seed = 23;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: readonly T[]): T => a[Math.floor(rnd() * a.length)];
const ODD = ["", "mks_grbl", "Werkstatt", `a"b<c>&d`, "it's", "😀", "<script>"];
const NET = "__net__";

function translators() {
  const dir = new URL("../src/i18n/lang/", import.meta.url);
  const langs = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);
  assert.equal(langs.length, 7);
  const trs: ((k: string) => string)[] = langs.map(d => (k: string) => d[k] ?? k);
  for (let i = 0; i < 5; i++) { const m = new Map<string, string>(); trs.push(k => { if (!m.has(k)) m.set(k, pick(["&", "<b>x</b>", "\"q\"", "it's", k, ""])); return m.get(k)!; }); }
  return trs;
}

// ---- ORIG: so hat connection.ts die Listen bis jetzt gebaut (nur die Eingaben als Werte statt aus dem Fenster)
const escO = (s: string) => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
function escHtmlO(s: string): string {
  return String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
}
type RawDev = { ip: string; port: number; kind: string; host?: string; firmware?: string; name?: string };
const isDefaultHost = (h: string) => /^(mks_grbl|grblhal|fluidnc)$/i.test(h);
function netFindOrig(t: (k: string) => string, net: string, devs: RawDev[], busy: string, dupHint: string) {
  const esc = escO;
  const label = (d: RawDev) => {
    const parts = [d.firmware, d.name, d.host && isDefaultHost(d.host) ? d.host : ""].filter(Boolean);
    return parts.length ? parts.join(" · ") : t(d.kind === "grbl" ? "net.grblUnknown" : d.kind === "connected" ? "net.connectedShort" : "net.openPort");
  };
  const busyLabel = () => busy;
  const portHint = (p: number) => p === 23 ? "Telnet" : p === 8080 ? "MKS" : p === 8780 ? "xTool" : "";
  return `
        <div class="net-find-head"><span>${esc(net ? t("net.foundIn") + net : t("net.found"))}</span>
          <button class="net-find-x" data-tip="${esc(t("upd.close"))}">✕</button></div>
        ${devs.length ? devs.map(d => `
          <button class="net-find-item${d.kind === "grbl" ? " grbl" : ""}${d.kind === "connected" ? " busy" : ""}" data-addr="${esc(d.ip + ":" + d.port)}"${d.kind === "connected" ? " disabled" : ""}>
            <span class="net-find-dot"></span>
            <span class="net-find-txt">${d.host && !isDefaultHost(d.host)
              ? `<b><span class="net-host">${esc(d.host)}</span><span class="net-ipline">${esc(d.ip)}:${d.port}</span></b>`
              : `<b>${esc(d.ip)}<em>:${d.port}</em></b>`}<small>${esc(label(d))}${portHint(d.port) ? " · " + portHint(d.port) : ""}</small></span>
            <span class="net-find-use">${esc(d.kind === "connected" ? busyLabel() : t("net.use"))}</span>
          </button>`).join("") : `<div class="net-find-none">${esc(t("net.none"))}</div>`}
        ${dupHint ? `<div class="net-find-dup">${esc(dupHint)}</div>` : ""}`;
}
type RawPort = { name: string; chip?: string; product?: string; hint: string };
function portsOrig(t: (k: string) => string, ruida: boolean, net: boolean, ports: RawPort[]) {
  const list = ports.map(p => {
    const extra = [p.chip, p.product].filter(Boolean).join(" · ");
    const hint = ruida ? "" : p.hint;
    return `<option value="${escHtmlO(p.name)}" title="${escHtmlO(hint)}">${ruida ? "🔌 USB: " : ""}${escHtmlO(p.name)}${extra ? " – " + escHtmlO(extra) : ""}${hint ? " (" + escHtmlO(hint) + ")" : ""}</option>`;
  }).join("");
  const none = ruida ? `<option value="" disabled>🔌 USB: ${escHtmlO(t("m.ruidaUsbNone"))}</option>` : `<option value="">${t("m.noPorts")}</option>`;
  return (net ? `<option value="${NET}">🌐 ${t("m.ruidaNet")}</option>` : "") + (list || none);
}
function k40Orig(t: (k: string) => string, n: number) {
  return n
    ? Array.from({ length: n }, (_, i) => `<option value="k40:${i}">🔌 ${t("m.k40Usb")}${n > 1 ? " " + (i + 1) : ""}</option>`).join("")
    : `<option value="k40:0">🔌 ${t("m.k40Usb")} – ${t("m.k40NotFound")}</option>`;
}
type RawSlot = { id: string; active: boolean; connected: boolean; state: string; mode: string; sub: string; job: { active: boolean; acked: number; total: number; paused: boolean } };
function slotsOrig(t: (k: string) => string, slots: RawSlot[], connected: boolean, n: number) {
  const escHtml = escHtmlO;
  const MODE_ICON: Record<string, string> = { mill: "🛠️", laser: "🔦", plasma: "🔥" };
  const rows = slots.map((s, i) => {
    const st = s.connected ? (s.state || "Idle") : "Offline";
    const pct = s.job.total ? Math.round((s.job.acked / s.job.total) * 100) : 0;
    const sub = s.connected ? s.sub : t("ms.notConnected");
    return `<button type="button" class="m-slot${s.active ? " active" : ""}" data-id="${escHtml(s.id)}" data-tip="${escHtml(t("ms.selectTip"))}">
          <span class="m-slot-dot ${slotStateClass(st)}"></span>
          <span class="m-slot-text"><b>${MODE_ICON[s.mode] || ""} ${escHtml(t("ms.machineN") + (i + 1))} · ${escHtml(t("mode." + s.mode))}</b>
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
  for (let i = 0; i < 1500; i++) {
    const t = trs[i % trs.length];
    // 📡-Suche
    const raw: RawDev[] = Array.from({ length: Math.floor(rnd() * 5) }, () => ({
      ip: pick(["192.168.1.50", "10.0.0.7", `1"2`]), port: pick([23, 80, 8080, 8780, 81, 0]), kind: pick(["grbl", "connected", "open"]),
      host: pick([undefined, ...ODD]), firmware: pick([undefined, "", "grblHAL 1.1f", "Grbl <1.1h>"]), name: pick([undefined, "", "MKS DLC32"]),
    }));
    const net = pick(["", "192.168.1.x"]), busy = t("net.connectedShort"), dup = pick(["", t("net.dupHint")]);
    const label = (d: RawDev) => {
      const parts = [d.firmware, d.name, d.host && isDefaultHost(d.host) ? d.host : ""].filter(Boolean);
      return parts.length ? parts.join(" · ") : t(d.kind === "grbl" ? "net.grblUnknown" : d.kind === "connected" ? "net.connectedShort" : "net.openPort");
    };
    const devs: NetDev[] = raw.map(d => ({
      ip: d.ip, port: d.port, kind: d.kind, host: d.host && !isDefaultHost(d.host) ? d.host : "", label: label(d),
      hint: d.port === 23 ? "Telnet" : d.port === 8080 ? "MKS" : d.port === 8780 ? "xTool" : "", use: d.kind === "connected" ? busy : t("net.use"),
    }));
    const nf = { head: net ? t("net.foundIn") + net : t("net.found"), closeTip: t("upd.close"), none: t("net.none"), dup, devs };
    const want = netFindOrig(t, net, raw, busy, dup);
    assert.equal(netFindTs(nf), want);
    assert.equal(netFindHtml(nf), want);
    assert.equal(rustNow<{ html: string }>("net_find", nf)?.html, want);
    // Port-Auswahl
    const ruida = rnd() < 0.3, withNet = rnd() < 0.5;
    const rp: RawPort[] = Array.from({ length: Math.floor(rnd() * 4) }, () => ({
      name: pick(["/dev/cu.usbserial-110", "COM3", `<evil" name>`, "it's"]), chip: pick([undefined, "", "CH340", "FTDI"]),
      product: pick([undefined, "", "USB Serial", "A&B"]), hint: pick(["", "Treiber nötig", "<x>"]),
    }));
    const po = { ruida, net: withNet, netVal: NET, ports: rp.map(p => ({ name: p.name, extra: [p.chip, p.product].filter(Boolean).join(" · "), hint: ruida ? "" : p.hint })),
      ruidaNet: t("m.ruidaNet"), ruidaUsbNone: t("m.ruidaUsbNone"), noPorts: t("m.noPorts") };
    const wantP = portsOrig(t, ruida, withNet, rp);
    assert.equal(portOptsTs(po), wantP);
    assert.equal(portOptsHtml(po), wantP);
    assert.equal(rustNow<{ html: string }>("port_opts", po)?.html, wantP);
    const n = pick([0, 1, 2, 3]);
    const k = { n, usb: t("m.k40Usb"), notFound: t("m.k40NotFound") };
    assert.equal(k40OptsTs(k), k40Orig(t, n));
    assert.equal(k40OptsHtml(k), k40Orig(t, n));
    // Maschinen-Plätze
    const slots: RawSlot[] = Array.from({ length: 1 + Math.floor(rnd() * 4) }, (_, j) => ({
      id: pick(["m1", "m2", `x"${j}`, "a'b"]), active: rnd() < 0.4, connected: rnd() < 0.7, state: pick(["", "Idle", "Run", "Jog", "Hold:0", "Hold", "Alarm", "Door", "Sleep"]),
      mode: pick(["mill", "laser", "plasma", "plotter"]), sub: pick(ODD),
      job: { active: rnd() < 0.5, acked: Math.floor(rnd() * 1000), total: pick([0, 3, 999, 1000]), paused: rnd() < 0.3 },
    }));
    const conn = slots.filter(s => s.connected).length, mc = rnd() < 0.5;
    const rows: SlotRow[] = slots.map((s, j) => ({
      id: s.id, active: s.active, state: s.connected ? (s.state || "Idle") : "Offline", mode: s.mode, name: t("ms.machineN") + (j + 1), modeText: t("mode." + s.mode),
      sub: s.connected ? s.sub : t("ms.notConnected"), job: s.job.active ? { pct: s.job.total ? Math.round((s.job.acked / s.job.total) * 100) : 0, paused: s.job.paused } : null,
    }));
    const si = { title: t("ms.title"), selectTip: t("ms.selectTip"), rows, add: mc ? t("ms.add") : null, stopAll: conn >= 2 ? { label: t("ms.stopAll"), tip: t("ms.stopAllTip") } : null };
    const wantS = slotsOrig(t, slots, mc, conn);
    assert.equal(slotsTs(si), wantS);
    assert.equal(slotsHtml(si), wantS);
    assert.equal(rustNow<{ html: string }>("m_slots", si)?.html, wantS);
    assert.equal(wantS.includes('id="m-stop-all"'), conn >= 2);
  }
});

test("stop all stays when Rust does not answer properly", () => {
  const si = { title: "M", selectTip: "", rows: [], add: null, stopAll: { label: "Stop", tip: "" } };
  assert.ok(slotsHtml(si).includes('<button type="button" id="m-stop-all"'));
  // kaputte Werte (NaN geht nicht durch JSON): das Fenster baut selbst, der Knopf bleibt
  const odd = { ...si, rows: [{ id: "a", active: true, state: "Run", mode: "laser", name: "1", modeText: "L", sub: "", job: { pct: NaN, paused: false } }] };
  assert.equal(slotsHtml(odd), slotsTs(odd));
  assert.ok(slotsHtml(odd).includes('id="m-stop-all"'));
  // Rust allein: unbekannte Werte geben einen Fehler statt einer Liste ohne Knopf
  assert.equal(rustNow("m_slots", { ...si, stopAll: { label: 5 } }), null);
});
