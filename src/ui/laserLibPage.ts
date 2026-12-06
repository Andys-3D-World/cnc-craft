/**
 * REITER "LASER-BIBLIOTHEK" (im Laser-Modus anstelle der Fräswerkzeuge)
 *
 * Aufbau wie die Werkzeug-Bibliothek der Fräse:
 *   links  – Liste der Laser-Ebenen (Farbe, Name, Kurzinfo, ★ = Standard-Ebene),
 *            ＋ neu, ⧉ kopieren, ▲▼ Reihenfolge (= Laser-Reihenfolge), Laser-Einstellungen
 *   rechts – Editor mit Vorschau (Linie / Füllen mit Linienabstand und Winkel),
 *            Leistung, Geschwindigkeit, Durchgänge, Luft, Material + Dicke, Notiz
 * Die Daten liegen in laserLayers.ts – dieselben Ebenen wie rechts im CAM-Bereich.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { formatScanText, parseScanText } from "../scanOffset";
import {
  LaserLayer, LaserMode, LAYER_COLORS, LAYERS_CHANGED, getLayers, getLayer, addLayer, updateLayer, removeLayer,
  duplicateLayer, moveLayer, activeLayer, setActiveLayer, layerInfo, laserSettings, setLaserSettings, FILL_KINDS, type FillKind
} from "../laserLayers";
import { openLaserPresetDialog } from "./laserPresetDialog";
import { fmtLenShort, unitName } from "../units";

function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}
const f2 = (v: number) => String(Math.round(v * 100) / 100);

/** Vorschläge für das Material-Feld (frei überschreibbar) */
const MAT_SUGGEST = ["plywood", "hardwood", "mdf", "acrylic", "cardboard", "paper", "leather", "cork", "felt", "slate", "glass", "anodized", "steel"];

const MODES: LaserMode[] = ["line", "fill", "fill+line"];

// ---------------------------------------------------------------------
// Vorschau-Bild
// ---------------------------------------------------------------------

/** Kleines Bild: Form mit Loch, je nach Art umrandet und/oder schraffiert */
export function laserPreviewSvg(l: Pick<LaserLayer, "color" | "mode" | "interval" | "angle" | "power" | "passes" | "air"> & { fillKind?: FillKind }, size = 200): string {
  const fill = l.mode !== "line", line = l.mode !== "fill";
  // Linienabstand übertrieben groß zeigen, sonst sieht man nichts
  const gap = Math.max(3.5, Math.min(16, l.interval * 45));
  const op = (0.35 + 0.65 * Math.max(0, Math.min(100, l.power)) / 100).toFixed(2);
  const path = "M40 45 h120 a14 14 0 0 1 14 14 v82 a14 14 0 0 1 -14 14 h-120 a14 14 0 0 1 -14 -14 v-82 a14 14 0 0 1 14 -14 z M100 74 a26 26 0 1 0 0.01 0 z";
  let hatch = "";
  if (fill) {
    const lines: string[] = [];
    for (let y = -150; y <= 150; y += gap) lines.push(`<line x1="-150" y1="${y.toFixed(2)}" x2="150" y2="${y.toFixed(2)}"/>`);
    const g = (a: number) => `<g transform="translate(100 100) rotate(${a})" stroke="${l.color}" stroke-width="1.6" opacity="${op}">${lines.join("")}</g>`;
    // Ringe: nur angedeutet (Kreise um das Loch und Rechtecke an der Wand reichen fürs Bild)
    const rings = () => { let o = ""; for (let r = 26 + gap; r < 120; r += gap) o += `<circle cx="100" cy="100" r="${r.toFixed(1)}"/>`; return `<g fill="none" stroke="${l.color}" stroke-width="1.6" opacity="${op}">${o}</g>`; };
    hatch = `<g clip-path="url(#llp-clip)">${l.fillKind === "rings" ? rings() : g(-l.angle) + (l.fillKind === "cross" ? g(90 - l.angle) : "")}</g>`;
  }
  const outline = line ? `<path d="${path}" fill="none" fill-rule="evenodd" stroke="${l.color}" stroke-width="2.4" opacity="${op}"/>` : "";
  const badges = [
    l.passes > 1 ? `<g transform="translate(150 12)"><rect width="40" height="20" rx="10" fill="rgba(255,255,255,0.12)"/><text x="20" y="14.5" text-anchor="middle">${l.passes}×</text></g>` : "",
    l.air ? `<g transform="translate(10 12)"><rect width="40" height="20" rx="10" fill="rgba(80,170,255,0.18)"/><text x="20" y="14.5" text-anchor="middle">💨</text></g>` : ""
  ].join("");
  return `<svg class="llp-svg" viewBox="0 0 200 200" width="${size}" height="${size}" xmlns="http://www.w3.org/2000/svg">
    <defs><clipPath id="llp-clip"><path d="${path}" clip-rule="evenodd"/></clipPath></defs>
    <rect x="1" y="1" width="198" height="198" rx="12" fill="#121218" stroke="rgba(255,255,255,0.08)"/>
    ${hatch}${outline}
    <g class="llp-badge" font-size="11" fill="#ddd">${badges}</g>
  </svg>`;
}

function infoLine(l: LaserLayer): string {
  const mat = [l.thickness > 0 ? `${fmtLenShort(l.thickness, 2)} ${unitName()}` : "", l.material].filter(Boolean).join(" ");
  return layerInfo(l) + (mat ? ` · ${mat}` : "");
}

// ---------------------------------------------------------------------
// Seite
// ---------------------------------------------------------------------

let sel: string | null = null;
let isNew = false;
/** Gerüst schon von Rust gezeichnet (Sprache gewechselt → neu aufbauen) */
let skel = false;

export function initLaserLibPage() {
  window.addEventListener(LAYERS_CHANGED, () => renderLaserLibPage(false));
  renderLaserLibPage();
}

/** Sprache gewechselt: komplett neu aufbauen */
export function rebuildLaserLibPage() {
  const page = document.getElementById("laser-lib-page");
  if (page) page.innerHTML = "";
  skel = false;
  renderLaserLibPage();
}

export function renderLaserLibPage(withEditor = true) {
  const page = document.getElementById("laser-lib-page");
  if (!page) return;
  const layers = getLayers();
  if (!isNew && (!sel || !getLayer(sel))) sel = activeLayer?.id || layers[0]?.id || null;
  // Stand jetzt festhalten, gezeichnet wird nach dem Laden (src-ui/laserlib.rs)
  const st = JSON.stringify(rustState()), ed = withEditor ? JSON.stringify(rustEditor()) : null;
  void loadRustUi().then(ui => {
    if (!skel || !page.querySelector(".tlp")) { ui!.mount_laser_lib(page, JSON.stringify(rustTexts()), rustHost()); skel = true; }
    ui!.laser_lib_state(st);
    if (ed) ui!.laser_lib_editor(ed);
  });
}

const rustTexts = () => Object.fromEntries([...keysWithPrefix("llib."), ...keysWithPrefix("laser."), "tl.notes", "dlg.cancel", "tool.save", "tool.create"].map(k => [k, t(k)]));
const glyph = (l: LaserLayer) => (l.mode === "line" ? "" : l.mode === "fill" ? "▦" : "▣");
function rustState() {
  const layers = getLayers();
  return {
    items: layers.map((l, i) => ({ id: l.id, color: l.color, glyph: glyph(l), no: String(i + 1), name: l.name, info: infoLine(l), sel: !isNew && l.id === sel, def: activeLayer?.id === l.id })),
    isNew, smax: String(laserSettings.sMax), dyn: laserSettings.dynamic, corner: laserSettings.cornerPower, cacc: String(laserSettings.cornerAccel),
    cmin: String(laserSettings.cornerMin), kerf: String(laserSettings.kerf), scan: formatScanText(laserSettings.scanOffsets),
    dupOff: isNew || !sel, upOff: isNew || layers[0]?.id === sel, downOff: isNew || layers[layers.length - 1]?.id === sel,
  };
}
function rustEditor() {
  const layer = isNew ? null : getLayer(sel), src = editorSrc(layer);
  return {
    id: layer ? layer.id : null, head: layer ? { color: layer.color, glyph: glyph(layer), name: layer.name } : null,
    name: src.name, color: src.color, mode: src.mode, material: src.material, notes: src.notes || "", air: src.air, fillKind: src.fillKind,
    vals: { power: String(src.power), speed: String(src.speed), passes: String(src.passes), leadin: String(src.leadIn), overcut: String(src.overcut),
      zstep: String(src.zStep), "fill-power": String(src.fillPower), "fill-speed": String(src.fillSpeed), interval: String(src.interval),
      angle: String(src.angle), thick: String(src.thickness) },
    colors: LAYER_COLORS, modes: MODES.map(m => ({ m, html: modeButtonHtml(m), tip: t("llib.modeTip." + m) })),
    kinds: FILL_KINDS.map(k => ({ k, label: t("laser.fillKind." + k) })),
    mats: MAT_SUGGEST.map(m => t("llib.mat." + m)), canDel: !!layer && getLayers().length > 1,
  };
}
function rustHost() {
  const pf = (v: string) => parseFloat(v);
  return {
    select: (id: string) => { sel = id; isNew = false; renderLaserLibPage(); },
    def: (id: string) => setActiveLayer(id),
    add: () => { isNew = true; renderLaserLibPage(); },
    presets: () => openLaserPresetDialog(id => { sel = id; isNew = false; renderLaserLibPage(); }),
    dup: () => { if (!sel) return; const c = duplicateLayer(sel); if (c) { sel = c.id; renderLaserLibPage(); } },
    up: () => { if (sel) moveLayer(sel, -1); },
    down: () => { if (sel) moveLayer(sel, 1); },
    dyn: (b: boolean) => setLaserSettings({ dynamic: b }),
    corner: (b: boolean) => setLaserSettings({ cornerPower: b }),
    /** Einstellung übernehmen; Rückgabe = Text fürs Feld (wie bisher nur bei S-Max, Spalt und Versatz) */
    setting: (key: string, v: string) => {
      if (key === "sMax") { setLaserSettings({ sMax: pf(v) }); return String(laserSettings.sMax); }
      if (key === "kerf") { setLaserSettings({ kerf: pf(v) }); return String(laserSettings.kerf); }
      if (key === "scan") { setLaserSettings({ scanOffsets: parseScanText(v) }); return formatScanText(laserSettings.scanOffsets); }
      if (key === "cornerAccel") setLaserSettings({ cornerAccel: pf(v) });
      if (key === "cornerMin") setLaserSettings({ cornerMin: pf(v) });
      return undefined;
    },
    preview: (json: string) => {
      const d = JSON.parse(json), p = previewOf(d.color, d.mode, d.air, d.fillKind, (k: string) => pf(d.vals[k]));
      return JSON.stringify({ svg: laserPreviewSvg(p.prev, 210), label: p.label, dpi: p.dpi });
    },
    ok: (json: string) => {
      const d = JSON.parse(json);
      saveLayer(d.id, layerData(d.name, d.color, d.mode, d.air, d.fillKind, d.material, d.notes, (k: string) => pf(d.vals[k])));
    },
    cancel: () => { isNew = false; renderLaserLibPage(); },
    del: (id: string) => { const l = getLayer(id); if (l) delLayer(l); },
  };
}

/** Werte für den Editor: die Ebene, oder Startwerte für eine neue (Farbe: die erste noch freie) */
function editorSrc(layer: LaserLayer | null): LaserLayer {
  const used = new Set(getLayers().map(l => l.color));
  return layer ? { ...layer } : {
    id: "", name: "", color: LAYER_COLORS.find(c => !used.has(c)) || LAYER_COLORS[0], mode: "line",
    power: 50, speed: 1000, fillPower: 50, fillSpeed: 1000, passes: 1, interval: 0.1, angle: 0, fillKind: "lines", air: false, leadIn: 0, overcut: 0, zStep: 0, material: "", thickness: 0, notes: ""
  };
}
/** Knopf-Inhalt einer Art (kleines Bild + Name) */
const modeButtonHtml = (m: LaserMode) => `
      ${laserPreviewSvg({ color: "#c9c9d6", mode: m, interval: 0.22, angle: 45, power: 100, passes: 1, air: false }, 40)}<span>${esc(t("laser.mode." + m))}</span>`;
/** Vorschau-Bild, Zeile darunter und dpi aus den Feldwerten */
function previewOf(color: string, mode: LaserMode, air: boolean, fillKind: FillKind, val: (k: string) => number) {
  const prev = { color, mode, interval: val("interval") || 0.1, angle: val("angle") || 0, power: val("power") || 0, passes: Math.max(1, Math.round(val("passes") || 1)), air, fillKind };
  const label = t("laser.info", { mode: t("laser.mode." + mode), p: f2(prev.power), f: f2(val("speed") || 0) }) + (prev.passes > 1 ? ` · ${prev.passes}×` : "");
  const iv = val("interval");
  return { prev, label, dpi: iv > 0 ? t("llib.dpi", { dpi: Math.round(25.4 / iv) }) : "" };
}
/** Eingaben → Ebenen-Daten (Prüfung von Name und Geschwindigkeit macht der Editor vorher) */
function layerData(name: string, color: string, mode: LaserMode, air: boolean, fillKind: FillKind, material: string, notes: string, val: (k: string) => number): Partial<LaserLayer> {
  return {
    name, color, mode,
    power: val("power"), speed: val("speed"), passes: val("passes"),
    interval: val("interval"), angle: val("angle"), air, leadIn: val("leadin") || 0,
    overcut: val("overcut") || 0, zStep: val("zstep") || 0, fillKind,
    fillPower: val("fill-power"), fillSpeed: val("fill-speed"),
    material: material.trim(), thickness: val("thick") || 0,
    notes
  };
}
/** Speichern: bestehende Ebene ändern oder neue anlegen */
function saveLayer(id: string | null, data: Partial<LaserLayer>) {
  if (id) { updateLayer(id, data); sel = id; }
  else { const n = addLayer(data); sel = n.id; isNew = false; }
  renderLaserLibPage();
}
function delLayer(layer: LaserLayer) {
  if (!window.confirm(t("laser.confirmDelete", { name: layer.name }))) return;
  sel = null;
  removeLayer(layer.id);
  renderLaserLibPage();
}
