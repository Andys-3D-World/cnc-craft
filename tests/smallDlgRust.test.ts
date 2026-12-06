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

// so hat testCardRead.ts die Tabelle bisher gebaut (pickTable mit Aufschrift/Kopf/Tönung je Abschnitt)
function tcTableOrig(kind: string, cells: TcCell[]): string {
  const esc = (s: string) => String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
  const [text, rowHead, tint]: [(c: TcCell) => string, (c: TcCell) => string, (c: TcCell) => number] =
    kind === "grid" ? [c => `${c.power}`, c => `${c.speed}`, c => 0.1 + 0.8 * c.power / 100]
      : kind === "interval" ? [c => `${c.v ?? c.interval}`, () => "", () => 0.45]
        : kind === "kerf" ? [c => `${c.v}`, () => "", () => 0.3] : [c => `${c.scanMm}`, c => `${c.speed}`, () => 0.3];
  const rows = [...new Set(cells.map(c => c.r))];
  return rows.map(r => {
    const inRow = cells.filter(c => c.r === r);
    const head = rowHead(inRow[0]);
    return `<div class="tc-row">${head ? `<span class="tc-head">${esc(head)}</span>` : ""}${inRow.map(c =>
      `<button type="button" class="tc-cell" data-r="${c.r}" data-c="${c.c}" style="--a:${tint(c).toFixed(2)}">${esc(text(c))}</button>`).join("")}</div>`;
  }).join("");
}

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
    const kind = pick(["grid", "interval", "kerf", "scan"] as const);
    const cells: TcCell[] = [];
    const nr = 1 + Math.floor(rnd() * 4), nc = 1 + Math.floor(rnd() * 5);
    for (let r = 0; r < nr; r++) for (let c = 0; c < nc; c++) {
      if (rnd() < 0.15) continue;
      cells.push({ r: rnd() < 0.1 ? -0 : r, c, power: pick(NUMS), speed: pick(NUMS), interval: pick(NUMS), v: rnd() < 0.3 ? undefined : pick(NUMS), scanMm: pick(NUMS) });
    }
    if (rnd() < 0.5) cells.reverse();
    const want = tcTableOrig(kind, cells);
    assert.equal(tcTableTs(kind, cells), want);
    assert.equal(tcTableHtml(kind, cells), want);
    if (kind !== "kerf" || cells.every(c => c.v !== undefined))
      assert.equal(rustNow<{ html: string }>("tc_table", { kind, cells: cells.map(c => ({ ...c, v: c.v ?? null })) })?.html, want);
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
  const bad: TcCell[] = [{ r: 0, c: 0, power: NaN, speed: 1, interval: 1 }];
  assert.equal(tcTableHtml("grid", bad), tcTableTs("grid", bad));
  assert.ok(tcTableTs("grid", bad).includes("--a:NaN"));
});
