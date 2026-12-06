// Kamera-Fenster: Lage, Verschieben, gemerkte Größe, Aufnahme-Anzeige, Adresse der IP-Kamera und die Anzeige der Knöpfe
// rechnet jetzt Rust (src-wasm/camwin.rs, Befehl cam_win; das Fenster src-ui/camw.rs nutzt dieselbe Rechnung). Muss genau
// das geben, was bisher in src/camera/camera.ts stand (die Stücke unten sind von dort kopiert) – auch mit Unsinn aus einer
// fremden Einstellungs-Datei (Texte, null, NaN, Listen).
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";

/** so liest src-ui/jsval.rs die Werte aus dem Fenster: wie JSON, aber NaN/Infinity als {"__n": …} */
const camWire = (v: unknown): string | null =>
  JSON.stringify(v, (_k, x) => (typeof x === "number" && !Number.isFinite(x) ? { __n: String(x) } : x)) ?? "null";

// ---- bisher in camera.ts ----
function placeOrig(vw: number, vh: number, win: any) {
  const w = Math.min(Math.max(win?.w || 420, 300), vw - 20);
  const h = Math.min(Math.max(win?.h || 380, 240), vh - 20);
  const x = Math.min(Math.max(win?.x ?? vw - w - 380, 10), vw - w - 10);
  const y = Math.min(Math.max(win?.y ?? 70, 50), vh - h - 10);
  return [x, y, w, h];
}
const dragOrig = (cx: number, cy: number, dx: number, dy: number, vw: number, vh: number) =>
  [Math.min(Math.max(cx - dx, 0), vw - 80), Math.min(Math.max(cy - dy, 40), vh - 40)];
const recOrig = (ms: number) => { const s = Math.floor(ms / 1000); return `● REC ${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };
const isStreamOrig = (u: string) => /stream|mjpe?g|video|action=stream|:81\b/i.test(u);
const normOrig = (u: string) => { const s = u.trim(); if (!s) return ""; return /^[a-z]+:\/\//i.test(s) ? s : "http://" + s; };
function viewOrig(cam: any, stream: boolean, rec: boolean) {
  return {
    rot: !!cam.rot180, mir: !!cam.mirror, ovl: !!cam.overlay, xh: !!cam.xh, live: !!cam.live, rec,
    recDisabled: cam.source !== "device" || !stream,
    photoDisabled: !(cam.source === "device" ? !!stream : cam.source === "ip" && !!cam.url),
    urlRow: cam.source === "ip",
    opacity: String(Math.round(cam.opacity * 100)),
  };
}

let seed = 9;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: readonly T[]): T => a[Math.floor(rnd() * a.length)];
const ODD: unknown[] = [undefined, null, 0, -0, 1, -5, 100, 299, 301, 420, 2000, 0.5, 12.5, NaN, Infinity, -Infinity, "", "0", "350", " 400 ", "abc", "1e3",
  true, false, [], [500], ["x"], {}, 1e21];
const URLS = ["", "  ", "192.168.1.5", " 192.168.1.5:81/stream ", "http://a:81", "http://a:810/x", "http://a:81_/x", "http://a:81/", "HTTP://CAM/MJPG",
  "rtsp://x/video", "a/capture", "1://x", "://x", "　http://x　", "x:81", "x:81a", "ws+tls://x", "http://ſtream", "http://ACTION=STREAM"];

const num = (v: unknown) => (typeof v === "number" && Number.isNaN(v) ? "NaN" : v);
test("camera window place, drag, texts and buttons from Rust equal the window's", () => {
  for (let i = 0; i < 20000; i++) {
    const vw = pick([800, 1024, 1600, 2560, 320]), vh = pick([600, 900, 1440, 200]);
    const win = rnd() < 0.15 ? pick([null, undefined, "x", 5, []]) : Object.fromEntries(["x", "y", "w", "h"].filter(() => rnd() < 0.8).map(k => [k, rnd() < 0.6 ? Math.round(rnd() * 2000) : pick(ODD)]));
    const got = rustNow<unknown[]>("cam_win", { place: { vw, vh, saved: JSON.parse(camWire(win) ?? "null") } });
    assert.deepEqual(got?.map(num), placeOrig(vw, vh, win).map(num), JSON.stringify(win));

    const d = [rnd() * 3000 - 500, rnd() * 2000 - 300, rnd() * 400, rnd() * 50, vw, vh];
    assert.deepEqual(rustNow("cam_win", { drag: d }), dragOrig(d[0], d[1], d[2], d[3], d[4], d[5]));
    const r = [rnd() * 2000 - 100, rnd() * 1000, 300 + rnd() * 500, 240 + rnd() * 400].map(v => pick([v, Math.round(v) + 0.5, Math.round(v) - 0.5]));
    assert.deepEqual(rustNow<number[]>("cam_win", { remember: r })?.map(v => v + 0), r.map(v => Math.round(v) + 0));
    const ms = Math.floor(rnd() * 4_000_000);
    assert.equal(rustNow("cam_win", { rec: Math.floor(ms / 1000) }), recOrig(ms));
    const u = pick(URLS);
    assert.deepEqual(rustNow("cam_win", { url: u }), { norm: normOrig(u), stream: isStreamOrig(u) });

    const cam: any = {};
    for (const k of ["rot180", "mirror", "overlay", "xh", "live"]) if (rnd() < 0.9) cam[k] = rnd() < 0.7 ? rnd() < 0.5 : pick(ODD);
    cam.source = pick(["device", "ip", "", "x", null, 1]);
    cam.url = rnd() < 0.5 ? pick(URLS) : pick(ODD);
    cam.opacity = rnd() < 0.7 ? Math.round(rnd() * 100) / 100 + pick([0, 0.005, -0.005]) : pick(ODD);
    const stream = rnd() < 0.5, rec = rnd() < 0.3;
    const view = rustNow("cam_win", { view: JSON.parse(camWire({ ...cam, stream, rec })!) });
    assert.deepEqual(view, viewOrig(cam, stream, rec), JSON.stringify({ ...cam, o: String(cam.opacity) }));
  }
});
