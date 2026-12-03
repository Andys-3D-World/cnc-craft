/**
 * BOX-GENERATOR – Fenster: Maße eingeben, Vorschau, Platten aufs Bett legen. Die Geometrie entsteht in box.ts.
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm, options } from "./editorState";
import { createPolyline, MM_TO_PIXEL } from "../shapeTransform";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { outerSize, diceMinHeight, diceAngle, BOX_TYPES, BOX_GROUPS, LIDDED, isFlex, type BoxOptions, type BoxType, type Panel } from "../box";
import { dialogCalc, rustOnly } from "../dialogCalc";
import { Box3DView } from "./box3d";
import { asLength } from "../units";

/** die Platten rechnet nur noch Rust (boxgen.rs: in der App und im Fenster als WebAssembly) */
type Panels = Panel[];

/** Prüfungen mit den fertigen Platten (die Maße prüft validSizes im Dialog vorher) */
function validPanels(b: BoxOptions, ps: Panels): boolean {
  if ((b.type === "hingetop" || b.type === "hingeduo" || b.type === "jewel") && !ps.some(p => p.name === "hingeLid")) return false;
  // Vieleck-Kiste: Wände brauchen Platz für mindestens einen Zapfen (3 t breit)
  if (b.type === "hex" && !ps.some(p => p.name === "hexWall" && p.w >= 3 * b.t && p.h > 3 * b.t)) return false;
  if (b.type === "dice" && ps.filter(p => p.name === "ramp").length < 2) return false; // mindestens zwei Rampen
  if ((b.type === "cabinet" || b.type === "slidebook") && !ps.some(p => p.name === "drPlate")) return false;      // Fächer zu niedrig
  return true;
}

const KEY = "cnc_craft_box";
const VIEW_KEY = "cnc_craft_box_view"; // Vorschau: "2d" (Platten) oder "3d" (fertige Kiste)
const DEF: BoxOptions = { w: 100, d: 80, h: 50, inner: false, t: 3, finger: 9, lid: true, kerf: 0.1, type: "closed", nx: 1, ny: 2, overhang: 5, shelves: 2, radius: 15, sides: 6, tool: 0 };

function loadBox(): BoxOptions {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: any = { ...DEF };
    for (const k of ["w", "d", "h", "t", "finger", "kerf", "nx", "ny", "overhang", "shelves", "radius", "sides", "tool"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    for (const k of ["inner", "lid"] as const) if (typeof s[k] === "boolean") o[k] = s[k];
    o.type = BOX_TYPES.includes(s.type) ? s.type : (o.lid ? "closed" : "open");
    return o;
  } catch { return { ...DEF }; }
}

/** Platten nebeneinander (Reihen) – Rückgabe: Rechtecke der Lage in mm */
export function layout(panels: { w: number; h: number }[], gap: number, maxW: number): { x: number; y: number }[] {
  const pos: { x: number; y: number }[] = [];
  let x = 0, y = 0, rowH = 0;
  for (const p of panels) {
    if (x > 0 && x + p.w > maxW) { x = 0; y += rowH + gap; rowH = 0; }
    pos.push({ x, y });
    x += p.w + gap; rowH = Math.max(rowH, p.h);
  }
  return pos;
}

/** 2D-Vorschau: alle Platten nebeneinander (Bezeichnungen sind eigene Übersetzungen) */
export function panelsPreview(svg: SVGSVGElement, ps: Panel[], rowW: number) {
  const pos = layout(ps, 4, rowW);
  let W = 0, H = 0;
  ps.forEach((p, i) => { W = Math.max(W, pos[i].x + p.w); H = Math.max(H, pos[i].y + p.h); });
  svg.setAttribute("viewBox", `-2 -2 ${W + 4} ${H + 4}`);
  svg.innerHTML = ps.map((p, i) => {
    const ring = (pts: { x: number; y: number }[]) => pts.map((q, k) => `${k ? "L" : "M"}${(pos[i].x + q.x).toFixed(2)},${(pos[i].y + p.h - q.y).toFixed(2)}`).join("") + "Z";
    const d = ring(p.pts) + (p.holes || []).map(ring).join("");
    const ln = (p.lines || []).map(l => ring(l).slice(0, -1)).join("");
    return `<path d="${d}" fill-rule="evenodd" class="box-panel"/>${ln ? `<path d="${ln}" class="box-cut"/>` : ""}<text x="${pos[i].x + p.w / 2}" y="${pos[i].y + p.h / 2}" class="box-lbl" style="font-size:${Math.max(4, Math.min(p.w, p.h) / 6)}px">${t("box.p." + p.name)}</text>`;
  }).join("");
}

/** Platten aufs Bett legen: Platte + ihre Ausschnitte als Gruppe – sie bewegen sich zusammen */
export function panelsToBed(ps: Panel[], source: string) {
  const bed = bedSizeMm();
  const pos = layout(ps, 5, Math.max(bed.w - 20, Math.max(...ps.map(p => p.w))));
  const st = app();
  const toW = (i: number, pts: { x: number; y: number }[]) => pts.map(q => ({ x: (10 + pos[i].x + q.x) * MM_TO_PIXEL, y: (10 + pos[i].y + q.y) * MM_TO_PIXEL }));
  const made: any[] = [];
  ps.forEach((p, i) => {
    const gid = p.holes?.length || p.lines?.length ? "box-" + Math.random().toString(36).slice(2, 10) : undefined;
    const extra = gid ? { source, groupId: gid } : { source };
    made.push(createPolyline(toW(i, p.pts), true, "outside", extra));
    for (const hl of p.holes || []) made.push(createPolyline(toW(i, hl), true, "inside", extra));
    for (const ln of p.lines || []) made.push(createPolyline(toW(i, ln), false, "on-line", extra));
  });
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}

/** Texte für das Fenster in Rust (src-ui/boxw.rs), schon übersetzt – alle box.*-Texte */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("box."), "fbx.err.toolThick", "dlg.cancel"];
  const out: Record<string, string> = Object.fromEntries(keys.map(k => [k, t(k)]));
  out._icon = icon("boxgen", 20);
  return out;
}

/** Platten einfügen, Werte merken, melden – für beide Fenster */
function insertBox(ps: Panel[], b: BoxOptions, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, b);
  panelsToBed(ps, t("box.title"));
  log(t("box.done", { n: ps.length }));
  done();
}

export function openBoxDialog(log: (s: string) => void, done: () => void) {
  // Test-Schalter „Rust“: das Fenster selbst in Rust (src-ui/boxw.rs); ohne Rust das bisherige Fenster
  if (options.rust2d) {
    const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
    void loadRustUi().then(ui => inEdit(() => {
      if (!ui?.open_box_dialog) { openBoxDialogTs(log, done); return; }
      let view = "2d";
      try { if (localStorage.getItem(VIEW_KEY) === "3d") view = "3d"; } catch { /* egal */ }
      // die 3D-Ansicht zeichnet weiter box3d.ts – das Rust-Fenster gibt nur die Leinwand und die Platten
      const host = {
        mk3d: (canvas: HTMLCanvasElement) => {
          const v = new Box3DView(canvas);
          return (json: string, th: number, explode: number) => v.setPanels(JSON.parse(json), th, explode);
        },
        saveView: (mode: string) => { try { localStorage.setItem(VIEW_KEY, mode); } catch { /* egal */ } },
      };
      try {
        ui.open_box_dialog(JSON.stringify(rustTexts()), JSON.stringify(loadBox()), view, host, (json: string) => {
          const { o, r } = JSON.parse(json) as { o: BoxOptions; r: Panel[] };
          if (!r.length) return;
          insertBox(r, o, log, done);
        });
      } catch (e) { console.warn("box window in Rust failed:", e); openBoxDialogTs(log, done); }
    }));
    return;
  }
  openBoxDialogTs(log, done);
}

function openBoxDialogTs(log: (s: string) => void, done: () => void) {
  const o = loadBox();
  document.getElementById("box-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "box-dialog-overlay";
  ov.className = "dlg-overlay";
  const num = (id: string, key: string, v: number, step = "1", min = "0") =>
    `<label class="prop-row">${t(key)}<input id="${id}" type="number" step="${step}" min="${min}" value="${v}" class="prop-input"></label>`;
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:560px;">
      <h3>${icon("boxgen", 20)}${t("box.title")}</h3>
      <div class="dlg-hint">${t("box.desc")}</div>
      <label class="prop-row">${t("box.type")}
        <select id="box-type" class="prop-input" style="width:auto;">${Object.entries(BOX_GROUPS).map(([g, list]) => `<optgroup label="${t("box.group." + g)}">${list.map(k => `<option value="${k}">${t("box.type." + k)}</option>`).join("")}</optgroup>`).join("")}</select></label>
      <div id="box-tdesc" class="dlg-hint"></div>
      <div class="box-grid">
        <div class="box-fields">
          ${num("box-w", "box.w", o.w)}
          <div class="box-x" data-not="hex money">${num("box-d", "box.d", o.d)}</div>
          ${num("box-h", "box.h", o.h)}
          <label class="prop-row" style="cursor:pointer;"><span>${t("box.inner")}</span><input id="box-inner" type="checkbox" ${o.inner ? "checked" : ""} style="width:auto;"></label>
          ${num("box-t", "box.t", o.t, "0.1", "0.5")}
          <div class="box-x" data-not="money">${num("box-f", "box.finger", o.finger, "0.5", "1")}</div>
          <div class="box-x" data-for="tray traylid jewel">${num("box-nx", "box.nx", o.nx ?? 1, "1", "0")}${num("box-ny", "box.ny", o.ny ?? 2, "1", "0")}</div>
          <div class="box-x" data-for="drawer slidebook">${num("box-ov", "box.overhang", o.overhang ?? 5, "1", "0")}</div>
          <div class="box-x" data-for="shelf cabinet">${num("box-sh", "box.shelves", o.shelves ?? 2, "1", "0")}</div>
          <div class="box-x" data-for="flex flexcup">${num("box-rad", "box.radius", o.radius ?? 15, "1", "2")}</div>
          <div class="box-x" data-for="hex">${num("box-sides", "box.sides", o.sides ?? 6, "1", "3")}</div>
          <div class="box-x" data-not="flex flexcup money">${asLength(num("box-tool", "box.tool", o.tool ?? 0, "0.5", "0"))}</div>
          ${num("box-kerf", "box.kerf", o.kerf, "0.01", "0")}
        </div>
        <div class="box-prev">
          <div class="box-view">
            <button type="button" class="btn-secondary" data-view="2d">${t("box.view.flat")}</button>
            <button type="button" class="btn-secondary" data-view="3d">🧊 ${t("box.view.3d")}</button>
          </div>
          <svg id="box-svg" viewBox="0 0 100 100"></svg>
          <canvas id="box-3d" class="box-3d" title="${t("box.view.hint")}"></canvas>
          <label class="prop-row box-3d-only">${t("box.view.explode")}<input id="box-explode" type="range" min="0" max="1" step="0.05" value="0" style="width:110px;"></label>
          <div class="dlg-hint box-3d-only">${t("box.view.hint")}</div>
          <div id="box-info" class="dlg-hint"></div>
        </div>
      </div>
      <div class="dlg-hint">${t("box.hint")}</div>
      <div class="dlg-buttons">
        <button id="box-cancel" class="btn-secondary">${t("dlg.cancel")}</button>
        <button id="box-ok" class="btn-primary">✔ ${t("box.create")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = <E extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector("#" + id) as E;
  const view3d = new Box3DView($<HTMLCanvasElement>("box-3d"));
  let mode: "2d" | "3d" = "2d";
  try { if (localStorage.getItem(VIEW_KEY) === "3d") mode = "3d"; } catch { /* egal */ }
  const read = (): BoxOptions => {
    const n = (id: string, d: number) => { const v = parseFloat($(id).value); return Number.isFinite(v) && v >= 0 ? v : d; };
    const type = $<HTMLSelectElement>("box-type").value as BoxType;
    return { w: n("box-w", o.w), d: n("box-d", o.d), h: n("box-h", o.h), inner: $("box-inner").checked, t: n("box-t", o.t),
      finger: n("box-f", o.finger), lid: LIDDED.includes(type), kerf: n("box-kerf", o.kerf), type,
      nx: Math.round(n("box-nx", o.nx ?? 1)), ny: Math.round(n("box-ny", o.ny ?? 2)), overhang: n("box-ov", o.overhang ?? 5),
      shelves: Math.min(20, Math.round(n("box-sh", o.shelves ?? 2))), radius: n("box-rad", o.radius ?? 15),
      sides: Math.max(3, Math.min(12, Math.round(n("box-sides", o.sides ?? 6)))),
      tool: isFlex(type) || type === "money" ? 0 : n("box-tool", o.tool ?? 0) };
  };
  /** Prüfungen der Maße – ohne Platten (die prüft validPanels mit dem Ergebnis) */
  const validSizes = (b: BoxOptions) => {
    if (!(b.t > 0)) return false;
    if (b.type === "money") return !b.inner ? Math.min(b.w, b.h) > 12 * Math.max(b.t, 3) : Math.min(b.w, b.h) > 20;
    if (Math.min(b.w, b.d, b.h) <= (b.inner ? 0 : 3 * b.t)) return false;
    const { H } = outerSize(b);
    if ((b.tool ?? 0) > 0.67 * b.t) return false;
    if ((b.type === "hingetop" || b.type === "hingeduo") && H < 6 * b.t) return false;
    if (b.type === "jewel" && H < 9 * b.t + 3) return false;         // Trennwände unter dem schwenkenden Deckel
    if (b.type === "slide" && H < 6 * b.t + 2) return false;         // Platz für Futter + Deckel + Leiste
    if (isFlex(b.type) && H < 6 * Math.max(2, b.t) + 8) return false;   // Aussparungen oben/unten + Biegescharnier + Verschluss
    return true;
  };
  // in der App rechnet Rust die Platten (boxgen.rs) – auch ohne Schnittspalt für die 3D-Ansicht –, sonst box.ts
  const calc = dialogCalc<BoxOptions, Panels>("box_check", b => ({ o: b }), rustOnly("box_check"), (ps, b) => showResult(ps, b));
  const calc3d = dialogCalc<BoxOptions, Panels>("box_check", b => ({ o: b }), rustOnly("box_check"), (ps, b) => {
    if (mode === "3d") view3d.setPanels(ps, b.t, parseFloat($("box-explode").value) || 0);
  });
  const showInvalid = (b: BoxOptions) => {
    calc3d.drop();
    ($<HTMLElement>("box-svg") as unknown as SVGSVGElement).innerHTML = ""; view3d.setPanels([], b.t, 0);
    // Würfelturm: meist fehlt nur Höhe – sagen, wie viel (bei Innenmaßen ohne den Boden)
    const need = b.type === "dice" ? diceMinHeight(b) - (b.inner ? b.t : 0) : 0;
    $<HTMLElement>("box-info").textContent = need > b.h ? t("box.dice.minH", { h: need }) : (b.tool ?? 0) > 0.67 * b.t ? t("fbx.err.toolThick") : t("box.tooSmall");
    $<HTMLButtonElement>("box-ok").disabled = true;
  };
  const preview = () => {
    const b = read();
    // Zusatzfelder nur bei der passenden Art
    ov.querySelectorAll<HTMLElement>(".box-x").forEach(el => {
      const on = el.dataset.for ? el.dataset.for.split(" ").includes(b.type!) : !(el.dataset.not || "").split(" ").includes(b.type!);
      el.style.display = on ? "" : "none";
    });
    $<HTMLElement>("box-tdesc").textContent = t("box.tdesc." + b.type);
    const svg = $<HTMLElement>("box-svg") as unknown as SVGSVGElement;
    ov.querySelectorAll<HTMLElement>("[data-view]").forEach(el => el.classList.toggle("active", el.dataset.view === mode));
    svg.style.display = mode === "2d" ? "" : "none";
    ov.querySelectorAll<HTMLElement>(".box-3d, .box-3d-only").forEach(el => { el.style.display = mode === "3d" ? "" : "none"; });
    if (!validSizes(b)) { calc.drop(); showInvalid(b); return; }
    calc.request(b);
  };
  const showResult = (ps: Panels, b: BoxOptions) => {
    if (!validPanels(b, ps)) { showInvalid(b); return; }
    const svg = $<HTMLElement>("box-svg") as unknown as SVGSVGElement;
    const info = $<HTMLElement>("box-info");
    $<HTMLButtonElement>("box-ok").disabled = false;
    // 2D: Platten nebeneinander; 3D: fertige Kiste (ohne Schnittspalt, der ist zu klein zum Sehen)
    if (mode === "3d") calc3d.request({ ...b, kerf: 0 });
    panelsPreview(svg, ps, Math.max(b.w, b.d) * 2.4);
    const os = outerSize(b);
    info.textContent = t("box.info", { n: ps.length, w: os.W.toFixed(1), d: os.D.toFixed(1), h: os.H.toFixed(1) });
    if (b.type === "dice") info.textContent += " · " + t("box.dice.angle", { a: Math.round(diceAngle(b)), n: ps.filter(p => p.name === "ramp").length });
  };
  $<HTMLSelectElement>("box-type").value = o.type || "closed";
  ov.querySelectorAll("input, select").forEach(i => i.addEventListener("input", preview));
  ov.querySelectorAll<HTMLElement>("[data-view]").forEach(el => el.addEventListener("click", () => {
    mode = el.dataset.view === "3d" ? "3d" : "2d";
    try { localStorage.setItem(VIEW_KEY, mode); } catch { /* egal */ }
    preview();
  }));
  preview();
  const close = () => { calc.close(); calc3d.close(); ov.remove(); };
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); if (e.key === "Enter") $<HTMLElement>("box-ok").click(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  $<HTMLElement>("box-cancel").onclick = close;
  let inserting = false;
  $<HTMLElement>("box-ok").onclick = async () => {
    if (inserting || !validSizes(read())) return;
    preview();
    inserting = true;
    const got = await calc.settle().finally(() => { inserting = false; });
    if (!got || !ov.isConnected || !validPanels(got.o, got.r)) return;
    close();
    insertBox(got.r, got.o, log, done);
  };
}
