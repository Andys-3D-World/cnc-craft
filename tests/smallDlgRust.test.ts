// Kleine Fenster und Listen: Formen-Bibliothek, Testkarte ablesen, Kamera-Quellen. Ihr HTML kommt jetzt aus Rust
// (src-wasm/smalldlg.rs). Muss genau das geben, was die *Ts-Fassungen in src/ui/smallDlgHtml.ts geben (die bisherigen
// aus shapeLibrary.ts, testCardRead.ts, camera.ts): alle sieben Sprachen, Texte mit & < > " ', krumme Zahlen, -0.
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import {
  camSrcHtml, camSrcTs, slDlgHtml, slDlgTs, slGridHtml, slGridTs, tcDivHtml, tcDivTs, tcDlgHtml, tcDlgTs, tcHelpHtml, tcHelpTs,
  tcTableHtml, tcTableTs, type TcCell,
} from "../src/ui/smallDlgHtml.ts";

let seed = 11;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: readonly T[]): T => a[Math.floor(rnd() * a.length)];
const NUMS = [0, -0, 1, 50, 100, 0.1, 0.125, 0.005, 0.45, 12.5, 1e21, 1e-7, 123456.789, -3, 0.30000000000000004, 2.5e-5, 0.9];
const ODD = ["", "Holz", `a"b<c>&d`, "it's", "😀 Holz", "<script>", "3 mm"];
const CATS = ["basic", "stars", "symbols", "maker"];

function translators() {
  const dir = new URL("../src/i18n/lang/", import.meta.url);
  const langs = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);
  assert.equal(langs.length, 7);
  const trs: ((k: string) => string)[] = langs.map(d => (k: string) => d[k] ?? k);
  for (let i = 0; i < 5; i++) { const m = new Map<string, string>(); trs.push(k => { if (!m.has(k)) m.set(k, pick(["&", "<b>x</b>", "\"q\"", "it's", k, ""])); return m.get(k)!; }); }
  return trs;
}

test("small dialogs and lists from Rust equal the window's", () => {
  const trs = translators();
  for (let i = 0; i < 1200; i++) {
    const tr = trs[i % trs.length];
    // Formen-Bibliothek
    const sl = { size: pick(NUMS), cats: rnd() < 0.8 ? CATS : ["basic", `x"y`] };
    assert.equal(slDlgHtml(tr, sl), slDlgTs(tr, sl));
    const items = Array.from({ length: Math.floor(rnd() * 6) }, (_, j) => ({ id: pick(["star5", "heart", "x" + j]), name: pick(ODD), svg: `<svg viewBox="0 0 46 46"><path d="M0 0L${j} 4Z"/></svg>` }));
    assert.equal(slGridHtml(items), slGridTs(items));
    assert.equal(rustNow<{ html: string }>("sl_grid", { items })?.html, slGridTs(items));
    // Testkarte
    assert.equal(tcHelpHtml(tr), tcHelpTs(tr));
    const tc = { material: pick(ODD), thickness: pick(NUMS) };
    assert.equal(tcDlgHtml(tr, tc), tcDlgTs(tr, tc));
    const cells: TcCell[] = [];
    const nr = 1 + Math.floor(rnd() * 4), nc = 1 + Math.floor(rnd() * 5);
    for (let r = 0; r < nr; r++) for (let c = 0; c < nc; c++) {
      if (rnd() < 0.15) continue;
      cells.push({ r: rnd() < 0.1 ? -0 : r, c, text: rnd() < 0.5 ? `${pick(NUMS)}` : pick(ODD), head: rnd() < 0.5 ? "" : pick(ODD), tint: rnd() < 0.5 ? 0.1 + 0.8 * pick(NUMS) / 100 : pick([0.45, 0.3, 0.125, 0.005, 0.995]) });
    }
    if (rnd() < 0.5) cells.reverse();
    assert.equal(tcTableHtml(cells), tcTableTs(cells));
    assert.equal(rustNow<{ html: string }>("tc_table", { cells })?.html, tcTableTs(cells));
    const txt = tr(pick(["tcard.p.engrave", "tcard.p.kerf", "tcard.nothing"]));
    assert.equal(tcDivHtml("tc-sect", txt), tcDivTs("tc-sect", txt));
    assert.equal(tcDivHtml("dlg-hint", txt), tcDivTs("dlg-hint", txt));
    // Kamera-Quellen
    const cams = Array.from({ length: Math.floor(rnd() * 4) }, () => ({ id: pick(["", "abc123", `a"b&c`, "x'y"]), label: pick(ODD) }));
    assert.equal(camSrcHtml(tr, cams), camSrcTs(tr, cams));
  }
});

test("the lists really come from Rust, odd values use the window's own version", () => {
  const tx: Record<string, string> = { "cam.choose": "—", "cam.ipCam": "IP" };
  assert.equal(rustNow<{ html: string }>("cam_src", { cams: [{ id: "a", label: "b" }], tx })?.html, camSrcTs(k => tx[k], [{ id: "a", label: "b" }]));
  assert.equal(rustNow<{ html: string }>("tc_div", { cls: "tc-sect", text: "<x>" })?.html, tcDivTs("tc-sect", "<x>"));
  assert.equal(rustNow<{ html: string }>("tc_dlg", { material: "m", thickness: 3, tx: {} })?.html, tcDlgTs(k => k, { material: "m", thickness: 3 }));
  assert.equal(rustNow<{ html: string }>("sl_dlg", { size: 50, cats: CATS, tx: {} })?.html, slDlgTs(k => k, { size: 50, cats: CATS }));
  // NaN geht nicht durch JSON – dann baut das Fenster selbst
  assert.equal(tcDlgHtml(k => k, { material: "m", thickness: NaN }), tcDlgTs(k => k, { material: "m", thickness: NaN }));
  const bad: TcCell[] = [{ r: 0, c: 0, text: "a", head: "", tint: NaN }];
  assert.equal(tcTableHtml(bad), tcTableTs(bad));
  assert.ok(tcTableTs(bad).includes("--a:NaN"));
});
