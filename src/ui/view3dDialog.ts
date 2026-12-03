/**
 * 3D-ANSICHT: so sieht das Ergebnis aus – ausgeschnittene Teile aus Holz, Acryl … oder die Gravur auf dem
 * runden Teil (Drehachse). Frei drehbar mit der Maus (siehe view3d/viewer3d.ts).
 * Fräse zusätzlich (Standard): „Fräsergebnis“ – Materialabtrag aus dem echten G-Code mit der Form der Fräser
 * (view3d/carveSim.ts): Taschen, V-Carve, Inlays, stehen gebliebenes Material in Innenecken.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";
import { Viewer3D } from "../view3d/viewer3d";
import { partsScene, cylinderScene, carveScene, cylinderCarveScene, carveAlongY } from "../view3d/scenes";
import { carve, CarveResult } from "../view3d/carveSim";
import { generateGcodeFull } from "../cam";
import { threadMeshes } from "../view3d/threadMesh";
import { MATERIALS, MATERIAL_GROUPS, materialView, materialOptionsHtml } from "../materialView";
import { rotary } from "../rotary";
import { isLaser, isLathe, isMill, isPlasma } from "../machineMode";

const KEY = "cnc_craft_view3d";
function state(): any { return (window as any).cncState; }

type Mode = "parts" | "cylinder" | "carve" | "cylCarve";

/** zuletzt berechnetes Fräsergebnis (gleicher G-Code -> nicht neu rechnen) */
let carveCache: { key: string; res: CarveResult | null } | null = null;

/** was das Fenster beim Aufbau zeigt (Felder ein/aus, Dicke, Hinweis) */
type Layout = { mode: Mode; sheet: boolean; thick: string; hint: string };
interface V3dUi { layout(x: Layout): void; info(s: string): void }

const modeLabel = (md: Mode) => t(md === "parts" ? "v3d.modeParts" : md === "cylinder" ? "v3d.modeCyl" : md === "cylCarve" ? "v3d.modeCylCarve" : "v3d.modeCarve");

/** Zustand und Rechnung der 3D-Ansicht – für beide Fenster */
function v3dSetup(want: "auto" | Mode) {
  const shapes: any[] = state()?.shapes || [];
  let o = { material: materialView()?.id || "birch", thickness: isLaser() ? 3 : 6, sheet: false, lift: 12, spin: false, carveT: 0 };
  try { o = { ...o, ...JSON.parse(localStorage.getItem(KEY) || "{}") }; } catch { /* egal */ }
  if (!isLaser()) {
    // Fräse: Dicke = tiefste Schnitttiefe (falls vorhanden)
    const deep = Math.max(0, ...shapes.map(s => Math.abs(Number(s.millingDepth) || 0)));
    if (deep > 0) o.thickness = deep;
  }
  // Die Vorschau auf dem Teil kennt nur runde Rohteile – bei anderen Formen abgewickelt zeigen (mit Hinweis)
  const canCyl = rotary.on && !isPlasma() && !isLathe() && rotary.shape === "round";
  const flatNote = rotary.on && !isPlasma() && !isLathe() && rotary.shape !== "round" ? " " + t("rot.previewFlat", { name: t("rot.shape." + rotary.shape) }) : "";
  const mill = isMill();
  // Fräse mit Drehachse: Fräsergebnis auf dem runden Teil zuerst
  const modes: Mode[] = mill ? (canCyl ? ["cylCarve", "cylinder", "carve"] : ["carve", "parts"]) : canCyl ? ["parts", "cylinder"] : ["parts"];
  let mode: Mode = want === "auto" ? (canCyl ? modes.find(md => md !== "parts")! : modes[0])
    : want === "cylinder" && mill && canCyl ? "cylCarve" : modes.includes(want) ? want : modes[0];
  // Fräsergebnis: Materialdicke = Tiefe der Durchschnitte (außen/innen), sonst tiefste Stelle + 5 mm
  const autoCarveT = () => {
    const d = (list: any[]) => Math.max(0, ...list.map(s => Math.abs(Number(s.millingDepth) || 0)));
    const through = d(shapes.filter(s => s.millingMode === "outside" || s.millingMode === "inside"));
    return +(through > 0 ? through : Math.max(3, d(shapes) + 5)).toFixed(2);
  };
  const carveT = () => (o.carveT > 0 ? o.carveT : autoCarveT());
  let viewer: Viewer3D | null = null;
  let run = 0; // laufende Berechnung (neuer Aufbau / Schließen bricht die alte ab)
  let closed = false;
  const save = () => { try { localStorage.setItem(KEY, JSON.stringify(o)); } catch { /* egal */ } };

  const build = async (keepView: boolean, ui: V3dUi) => {
    const my = ++run;
    const m = MATERIALS.find(x => x.id === o.material) || MATERIALS[0];
    const carving = mode === "carve" || mode === "cylCarve";
    ui.layout({ mode, sheet: o.sheet, thick: String(mode === "carve" ? carveT() : o.thickness), hint: t(carving ? "v3d.hintCarve" : "v3d.hint") + flatNote });
    const info = ui.info;
    if (!viewer?.ok) { info(t("v3d.noGl")); return; }
    if (!shapes.length) { info(t("v3d.empty")); return; }
    if (mode === "cylinder") {
      viewer.setMeshes(cylinderScene(shapes, m, rotary.diameter, rotary.along), keepView);
      info(t("rot.info", { c: (Math.PI * rotary.diameter).toFixed(1), d: rotary.diameter }).replace(/ – .*$/, ""));
    } else if (carving) {
      // G-Code wie für die Maschine (ohne Drehachse), Fräser je Abschnitt in derselben Reihenfolge wie im G-Code
      const made = await generateGcodeFull(shapes, { flat: true, preview: true }), g = made.gcode;
      if (my !== run || closed) return;
      if (!g) { viewer.setMeshes([], keepView); info(made.none); return; }
      // Fräser je Abschnitt, wie cam.ts sie eingesetzt hat (die Zwiebelhaut kann am Ende noch einmal ein früheres Werkzeug holen)
      const sectionTools = made.sectionTools;
      const key = g + "|" + JSON.stringify(sectionTools);
      let res: CarveResult | null;
      if (carveCache?.key === key) res = carveCache.res;
      else {
        info(t("v3d.carving", { p: 0 }));
        const tools = sectionTools;
        res = await carve(g.split("\n"), tools, f => {
          if (my !== run || closed) return false;
          info(t("v3d.carving", { p: Math.round(f * 100) }));
          return true;
        });
        if (my !== run || closed) return;
        carveCache = { key, res };
      }
      if (!res) { viewer.setMeshes([], keepView); info(t("v3d.carveEmpty")); return; }
      if (mode === "cylCarve") {
        const r2 = rotary.along === "y" ? carveAlongY(res, Math.PI * rotary.diameter) : res;
        viewer.setMeshes(cylinderCarveScene(r2, m, rotary.diameter), keepView);
        info(t("v3d.carveInfo", { d: (-res.minZ).toFixed(2), c: res.cell.toFixed(2) }));
        return;
      }
      const T = carveT();
      // Gewindegänge zeigt das Höhenraster nicht – als eigenes Netz dazu (threadMesh.ts)
      const threads = made.threads;
      viewer.setMeshes([...carveScene(res, m, T), ...threadMeshes(threads, T, [m.base[0] / 255 * 0.8, m.base[1] / 255 * 0.8, m.base[2] / 255 * 0.8])], keepView);
      info(t("v3d.carveInfo", { d: (-res.minZ).toFixed(2), c: res.cell.toFixed(2) })
        + (-res.minZ > T + 1e-3 ? " · " + t("v3d.carveThrough", { t: T }) : ""));
    } else {
      const r = partsScene(shapes, m, { thickness: o.thickness, sheet: o.sheet, lift: o.lift });
      viewer.setMeshes(r.meshes, keepView);
      info(r.parts ? t("v3d.parts", { n: r.parts, t: o.thickness }) : t("v3d.noCut", { t: o.thickness }));
    }
  };
  return {
    o, modes, get mode() { return mode; },
    attach(cv: HTMLCanvasElement) { viewer = new Viewer3D(cv); viewer.spin = o.spin; },
    build,
    setMaterial(v: string) { o.material = v; save(); },
    /** false = ungültig, nichts neu bauen */
    setThick(text: string) {
      const v = parseFloat(text);
      if (!(v > 0)) return false;
      if (mode === "carve") o.carveT = v; else o.thickness = v;
      save();
      return true;
    },
    setSheet(b: boolean) { o.sheet = b; save(); },
    setLift(text: string) { o.lift = parseFloat(text) || 0; save(); },
    setSpin(b: boolean) { o.spin = b; if (viewer) viewer.spin = b; save(); },
    setMode(v: string) { mode = modes.includes(v as Mode) ? v as Mode : modes[0]; },
    close() { closed = true; viewer?.destroy(); },
  };
}

export function openView3D(want: "auto" | Mode = "auto") {
  const c = v3dSetup(want);
  if (options.rust2d) {
    void loadRustUi().then(ui => {
      if (!ui?.open_view3d) { openView3DTs(c); return; }
      document.getElementById("v3d-dialog-overlay")?.remove();
      const texts = Object.fromEntries([...keysWithPrefix("v3d."), "rot.material", "rot.spin", "dlg.close"].map(k => [k, t(k)]));
      let cb: ((json: string) => void) | null = null;
      // Ansicht und Info gehen an Rust (auch später, während das Fräsergebnis rechnet)
      const rui: V3dUi = { layout: x => cb?.(JSON.stringify({ layout: x })), info: s => cb?.(JSON.stringify({ info: s })) };
      let attached = false;
      const build = (keep: boolean) => {
        const cv = document.getElementById("v3d-cv") as HTMLCanvasElement | null;
        if (!cv) return;
        if (!attached) { attached = true; c.attach(cv); }
        void c.build(keep, rui);
      };
      ui.open_view3d(JSON.stringify(texts), JSON.stringify({
        modes: c.modes.length > 1 ? c.modes.map(md => ({ v: md, label: modeLabel(md) })) : [],
        mode: c.mode, material: c.o.material, sheet: c.o.sheet, lift: String(c.o.lift), spin: c.o.spin,
        groups: MATERIAL_GROUPS.map(g => ({ label: t("mat3d.g." + g), items: MATERIALS.filter(m => m.group === g).map(m => ({ id: m.id, label: t("mat3d." + m.id) })) })),
      }), {
        bind: (f: (json: string) => void) => { cb = f; },
        build,
        material: (v: string) => { c.setMaterial(v); build(true); },
        thick: (v: string) => { if (c.setThick(v)) build(true); },
        sheet: (b: boolean) => { c.setSheet(b); build(true); },
        lift: (v: string) => { c.setLift(v); build(true); },
        spin: (b: boolean) => c.setSpin(b),
        mode: (v: string) => { c.setMode(v); build(false); },
        close: () => c.close(),
      });
    });
    return;
  }
  openView3DTs(c);
}

function openView3DTs(c: ReturnType<typeof v3dSetup>) {
  document.getElementById("v3d-dialog-overlay")?.remove();
  const { o, modes } = c;
  const ov = document.createElement("div");
  ov.id = "v3d-dialog-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:min(1000px, calc(100vw - 32px));">
      <h3>🧊 ${t("v3d.title")}</h3>
      <canvas id="v3d-cv" style="width:100%;height:min(520px, calc(100vh - 260px));border-radius:10px;cursor:grab;display:block;"></canvas>
      <div class="v3d-bar">
        ${modes.length > 1 ? `<select id="v3d-mode" class="prop-input" style="width:auto;">${modes.map(md =>
          `<option value="${md}">${modeLabel(md)}</option>`).join("")}</select>` : ""}
        <label>${t("rot.material")} <select id="v3d-mat" class="prop-input" style="width:auto;">
          ${materialOptionsHtml(t)}</select></label>
        <label class="v3d-thickrow">${t("v3d.thick")} <input id="v3d-thick" type="number" min="0.2" step="0.5" class="prop-input" style="width:70px;"></label>
        <label class="eng-ck v3d-parts"><input type="checkbox" id="v3d-sheet"> ${t("v3d.sheet")}</label>
        <label class="v3d-parts v3d-lift">${t("v3d.lift")} <input id="v3d-lift" type="range" min="0" max="60" step="1" style="width:110px;"></label>
        <label class="eng-ck"><input type="checkbox" id="v3d-spin"> ${t("rot.spin")}</label>
        <span class="dlg-hint" id="v3d-info" style="margin-left:auto;"></span>
      </div>
      <div class="dlg-hint" id="v3d-hint"></div>
      <div class="dlg-buttons"><button id="v3d-close" class="btn-primary" style="margin-left:auto;">${t("dlg.close")}</button></div>
    </div>`;
  document.body.appendChild(ov);
  const $ = <E extends HTMLElement = HTMLInputElement>(id: string) => ov.querySelector("#" + id) as E;
  c.attach($<HTMLCanvasElement>("v3d-cv"));
  const info = $<HTMLElement>("v3d-info");
  $<HTMLSelectElement>("v3d-mat").value = o.material;
  $("v3d-sheet").checked = o.sheet;
  $("v3d-lift").value = String(o.lift);
  $("v3d-spin").checked = o.spin;
  if (modes.length > 1) $<HTMLSelectElement>("v3d-mode").value = c.mode;

  const ui: V3dUi = {
    layout: x => {
      ov.querySelectorAll<HTMLElement>(".v3d-parts").forEach(el => { el.style.display = x.mode === "parts" ? "" : "none"; });
      ov.querySelector<HTMLElement>(".v3d-thickrow")!.style.display = x.mode === "cylinder" || x.mode === "cylCarve" ? "none" : "";
      ov.querySelector<HTMLElement>(".v3d-lift")!.style.display = x.mode === "parts" && x.sheet ? "" : "none";
      $("v3d-thick").value = x.thick;
      $<HTMLElement>("v3d-hint").textContent = x.hint;
    },
    info: s => { info.textContent = s; },
  };
  const build = (keep: boolean) => { void c.build(keep, ui); };
  $<HTMLSelectElement>("v3d-mat").addEventListener("change", e => { c.setMaterial((e.target as HTMLSelectElement).value); build(true); });
  $("v3d-thick").addEventListener("change", () => { if (c.setThick($("v3d-thick").value)) build(true); });
  $("v3d-sheet").addEventListener("change", () => { c.setSheet($("v3d-sheet").checked); build(true); });
  $("v3d-lift").addEventListener("input", () => { c.setLift($("v3d-lift").value); build(true); });
  $("v3d-spin").addEventListener("change", () => c.setSpin($("v3d-spin").checked));
  if (modes.length > 1) $<HTMLSelectElement>("v3d-mode").addEventListener("change", e => {
    c.setMode((e.target as HTMLSelectElement).value);
    build(false);
  });
  build(false);

  const close = () => { c.close(); ov.remove(); };
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  $("v3d-close").onclick = close;
}
