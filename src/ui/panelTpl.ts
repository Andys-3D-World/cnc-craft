/**
 * KLEINE ABSCHNITTE DER RECHTEN SEITE (Spindel, Antasten, Laser-Ebenen, Plasma, Drehbank, Plotter, Rohteil, Orte …)
 * als HTML. Gebaut in Rust (src-wasm/panels.rs, Befehl ui_panel); die *Ts-Fassungen hier sind die bisherigen
 * (vorher direkt in den einzelnen src/ui/*Panel.ts) und springen ein, wenn Rust nicht antwortet.
 *
 * NUR DAS HTML: alle Knöpfe und Felder binden weiterhin die einzelnen Module über ihre ids (Spindel aus, Brenner,
 * Antasten … laufen unverändert in TypeScript). tests/panelTplRust.test.ts vergleicht Rust und TS Zeichen für Zeichen.
 * Die Rust-Vorlagen erzeugt scripts/genPanelTpl.mjs aus den Funktionen hier – nach einer Änderung neu erzeugen.
 */
import { rustNow, rustNowIfKnown } from "../wasm/rustNow.ts";
import { escapeAttr, escapeHtml } from "../i18n/htmlEsc.ts";
import { PLASMA_OPS, SPOT_MS_MIN, SPOT_MS_MAX } from "../plasmaSpot.ts";
import { MAX_PENS, SEND_BAUDS } from "../plotterCore.ts";
import { POSTS } from "../post/posts.ts";
import { MAX_NAME } from "../remnants.ts";
import { WCS_LIST } from "../wcs.ts";
import { XY_LIMITS } from "../xyProbe.ts";
import { TOOLBAR_TS } from "./toolbarTpl.ts";

export type Tr = (key: string) => string;
type S = Record<string, string>;

/** Antast-Arten (xyProbePanel.ts) */
export type XypKind = "outer" | "inner" | "edge" | "hole" | "part";
export const XYP_KINDS: XypKind[] = ["outer", "inner", "edge", "hole", "part"];
export const XYP_ICON: Record<XypKind, string> = { outer: "◳", inner: "◱", edge: "┃", hole: "◎", part: "▣" };

/** Vorlagen der Werkstatt-Geräte (workshopPanel.ts prüft, dass seine PRESETS genau diese sind) */
export const WS_PRESET_KEYS = ["shelly1", "shelly2", "tasmota", "tasmotaMqtt", "haWebhook", "http", "mqtt"];

const esc4 = escapeAttr;
const esc5 = (s: string) => escapeAttr(s).replace(/'/g, "&#39;");
const h = (tr: Tr) => ({
  T: (key: string) => `<span data-i18n="${key}">${escapeHtml(tr(key))}</span>`,
  tip: (key: string) => `data-i18n-tip="${key}" data-tip="${escapeAttr(tr(key))}"`,
  ph: (key: string) => `data-i18n-ph="${key}" placeholder="${escapeAttr(tr(key))}"`,
});

// ---------------------------------------------------------------------------------------------------------------------
// Laser (laserPanel.ts)

function modeSwitch(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="machine-switch" role="tablist">
      <button class="ms-btn" data-mode="mill" ${tip("mode.millTip")}>🛠️ ${T("mode.mill")}</button>
      <button class="ms-btn" data-mode="laser" ${tip("mode.laserTip")}>🔦 ${T("mode.laser")}</button>
      <button class="ms-btn" data-mode="plasma" ${tip("mode.plasmaTip")}>🔥 ${T("mode.plasma")}</button>
      <button class="ms-btn" data-mode="lathe" ${tip("mode.latheTip")}>🔩 ${T("mode.lathe")}</button>
      <button class="ms-btn" data-mode="plotter" ${tip("mode.plotterTip")}>✂️ ${T("mode.plotter")}</button>
    </div>`;
}

function laserLayers(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="menu-section-unified only-laser">
      <h3 class="menu-trigger">${T("laser.layers")}</h3>
      <div class="menu-body rp-box">
        <div id="laser-layer-list" class="ll-list"></div>
        <button id="laser-layer-new" class="btn-secondary btn-compact" ${tip("laser.newTip")}>＋ ${T("laser.newLayer")}</button>
        <div id="laser-layer-scope" class="tool-scope"></div>
      </div>
    </div>`;
}

function laserSettings(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="menu-section-unified only-laser">
      <h3 class="menu-trigger">${T("laser.settings")}</h3>
      <div class="menu-body rp-box">
        <div class="prop-row" ${tip("laser.sMaxTip")}>${T("laser.sMax")}<input type="number" id="laser-smax" min="1" step="1" class="prop-input"></div>
        <label class="prop-row" style="cursor:pointer;" ${tip("laser.dynamicTip")}><span>${T("laser.dynamic")}</span><input type="checkbox" id="laser-dynamic" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" ${tip("cam.avoidCutTip")}><span>${T("cam.avoidCut")}</span><input type="checkbox" id="laser-avoid" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" ${tip("cam.optOrderTip")}><span>${T("cam.optOrder")}</span><input type="checkbox" id="laser-order" style="width:auto;"></label>
        <div class="tool-scope">${T("laser.grblHint")}</div>
      </div>
    </div>`;
}

// ---------------------------------------------------------------------------------------------------------------------
// Plasma (plasmaPanel.ts)

function plasmaCuts(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="menu-section-unified only-plasma">
      <h3 class="menu-trigger">${T("plasma.cuts")}</h3>
      <div class="menu-body rp-box">
        <div id="plasma-cut-list" class="ll-list"></div>
        <button id="plasma-cut-new" class="btn-secondary btn-compact" ${tip("plasma.newTip")}>＋ ${T("plasma.newCut")}</button>
        <div id="plasma-cut-scope" class="tool-scope"></div>
        <div class="prop-row" id="plasma-op-row" style="display:none;" ${tip("pop.tip")}>${T("pop.label")}
          <select id="plasma-op" class="prop-input" style="width: 130px;">
            <option value="" disabled hidden data-i18n="pop.mixed">${T("pop.mixed")}</option>
            ${PLASMA_OPS.map(o => `<option value="${o}" data-i18n="pop.${o}">${T("pop." + o)}</option>`).join("")}
          </select>
        </div>
      </div>
    </div>`;
}

function plasmaSettings(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="menu-section-unified only-plasma">
      <h3 class="menu-trigger">${T("plasma.settings")}</h3>
      <div class="menu-body rp-box">
        <label class="prop-row" style="cursor:pointer;" ${tip("plasma.useZTip")}><span>${T("plasma.useZ")}</span><input type="checkbox" id="plasma-usez" style="width:auto;"></label>
        <div class="prop-row">${T("plasma.safeZ")}<input type="number" id="plasma-safez" min="0" step="1" class="prop-input"></div>
        <label class="prop-row" style="cursor:pointer;" ${tip("plasma.probeTip")}><span>${T("plasma.probe")}</span><input type="checkbox" id="plasma-probe" style="width:auto;"></label>
        <div class="prop-row" ${tip("plasma.probeOffsetTip")}>${T("plasma.probeOffset")}<input type="number" id="plasma-probe-offset" step="0.1" class="prop-input"></div>
        <div class="prop-row" ${tip("plasma.probeDistTip")}>${T("plasma.probeDist")}<input type="number" id="plasma-probe-dist" min="5" max="500" step="5" class="prop-input"></div>
        <div class="prop-row" ${tip("plasma.probeSkipTip")}>${T("plasma.probeSkip")}<input type="number" id="plasma-probe-skip" min="0" max="1000" step="10" class="prop-input"></div>
        <div class="prop-row" ${tip("plasma.overcutTip")}>${T("plasma.overcut")}<input type="number" id="plasma-overcut" min="0" step="0.5" class="prop-input"></div>
        <label class="prop-row" style="cursor:pointer;" ${tip("cam.avoidCutTip")}><span>${T("cam.avoidCut")}</span><input type="checkbox" id="plasma-avoid" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" ${tip("cam.optOrderTip")}><span>${T("cam.optOrder")}</span><input type="checkbox" id="plasma-order" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" ${tip("plasma.spreadTip")}><span>${T("plasma.spread")}</span><input type="checkbox" id="plasma-spread" style="width:auto;"></label>
        <div class="prop-row" ${tip("pop.spotMaxTip")}>${T("pop.spotMax")}<input type="number" id="plasma-spotmax" min="0" max="100" step="1" class="prop-input"></div>
        <div class="prop-row" ${tip("pop.spotTimeTip")}>${T("pop.spotTime")}<input type="number" id="plasma-spottime" min="${SPOT_MS_MIN}" max="${SPOT_MS_MAX}" step="10" class="prop-input"></div>
        <div class="prop-row" ${tip("pierce.tip")}>${T("pierce.label")}<span style="display:flex;gap:6px;align-items:center;"><b id="pierce-count"></b><button id="pierce-reset" type="button" class="btn-secondary btn-compact">${T("pierce.reset")}</button></span></div>
        <div class="prop-row" ${tip("pierce.limitTip")}>${T("pierce.limit")}<input type="number" id="pierce-limit" min="0" step="50" class="prop-input"></div>
        <div class="tool-scope">${T("plasma.hint")}</div>
      </div>
    </div>
    <div class="menu-section-unified only-plasma">
      <h3 class="menu-trigger">${T("thc.title")}</h3>
      <div class="menu-body rp-box">
        <div class="prop-row" ${tip("thc.modeTip")}>${T("thc.mode")}
          <select id="plasma-thc" class="prop-input" style="width: 130px;">
            <option value="none" data-i18n="thc.none">${T("thc.none")}</option>
            <option value="external" data-i18n="thc.external">${T("thc.external")}</option>
            <option value="grblhal" data-i18n="thc.grblhal">${T("thc.grblhal")}</option>
          </select>
        </div>
        <div class="prop-row thc-ext" ${tip("thc.outTip")}>${T("thc.out")}
          <select id="plasma-thc-out" class="prop-input" style="width: 130px;">
            <option value="M8">M8 (Flood)</option>
            <option value="M7">M7 (Mist)</option>
          </select>
        </div>
        <div class="prop-row thc-hal" ${tip("thc.antiDiveTip")}>${T("thc.antiDive")}<input type="number" id="plasma-antidive" min="0" step="1" class="prop-input"></div>
        <div class="prop-row" ${tip("thc.smallHoleTip")}>${T("thc.smallHole")}<input type="number" id="plasma-smallhole" min="0" step="1" class="prop-input"></div>
        <div class="prop-row" ${tip("thc.holeSpeedTip")}>${T("thc.holeSpeed")}<input type="number" id="plasma-holespeed" min="10" max="100" step="5" class="prop-input"></div>
        <div id="thc-hint" class="tool-scope"></div>
      </div>
    </div>`;
}

// ---------------------------------------------------------------------------------------------------------------------
// Drehbank (lathePanel.ts – eigenes T: maskiert auch " im Text)

const lh = (tr: Tr) => ({
  T: (k: string) => `<span data-i18n="${k}">${esc4(tr(k))}</span>`,
  tip: (k: string) => `data-i18n-tip="${k}" data-tip="${esc4(tr(k))}"`,
});

function lathePanel(tr: Tr): string {
  const { T, tip } = lh(tr);
  return `
    <div class="menu-section-unified only-lathe">
      <h3 class="menu-trigger">${T("lathe.title")}</h3>
      <div class="menu-body rp-box">
        <div class="tool-scope">${T("lathe.drawHint")}</div>
        <button id="lathe-open" class="btn-primary" ${tip("lathe.openTip")}>🔩 ${T("lathe.open")}</button>
        <button id="lathe-take" class="btn-secondary btn-compact" ${tip("lathe.takeTip")}>${T("lathe.take")}</button>
        <div id="lathe-info" class="tool-scope" style="white-space:pre-line;"></div>
      </div>
    </div>`;
}

function latheZero(tr: Tr): string {
  const { T, tip } = lh(tr);
  return `
    <div class="menu-section-unified only-lathe">
      <h3 class="menu-trigger">${T("lathe.zero")}</h3>
      <div class="menu-body rp-box" data-unit-scope="none">
        <div class="tool-scope">${T("lathe.zeroHint")}</div>
        <div class="prop-row" ${tip("lathe.zeroXTip")}>${T("lathe.zeroX")}<span style="display:flex;gap:4px;"><input type="number" id="lathe-zx" step="0.01" min="0" class="prop-input"><button id="lathe-zx-set" class="btn-secondary btn-compact">X</button></span></div>
        <div class="prop-row" ${tip("lathe.zeroZTip")}>${T("lathe.zeroZ")}<span style="display:flex;gap:4px;"><input type="number" id="lathe-zz" step="0.01" value="0" class="prop-input"><button id="lathe-zz-set" class="btn-secondary btn-compact">Z</button></span></div>
      </div>
    </div>`;
}

// ---------------------------------------------------------------------------------------------------------------------
// Plotter (plotterPanel.ts)

const ph3 = (tr: Tr) => {
  const { T, tip } = h(tr);
  return {
    T, tip,
    row: (key: string, field: string, tipKey?: string) =>
      `<div class="prop-row"${tipKey ? " " + tip(tipKey) : ""}>${T(key)}${field}</div>`,
    num: (id: string, step: string, min: string, max: string, unit = "") =>
      `<input type="number" id="${id}" step="${step}" min="${min}" max="${max}" class="prop-input"${unit ? ` data-unit="${unit}"` : ""}>`,
    check: (id: string, key: string, tipKey: string) =>
      `<label class="prop-row" style="cursor:pointer;" ${tip(tipKey)}><span>${T(key)}</span><input type="checkbox" id="${id}" style="width:auto;"></label>`,
  };
};

function plotterPen(tr: Tr): string {
  const { T, row } = ph3(tr);
  return `
    <div class="menu-section-unified only-plotter needs-sel" id="plt-pen-sec">
      <h3 class="menu-trigger">${T("plt.penTitle")}</h3>
      <div class="menu-body rp-box">
        ${row("plt.pen", `<select id="plt-pen" class="prop-input" style="width: 150px;">${Array.from({ length: MAX_PENS }, (_, i) => `<option value="${i + 1}">${i + 1}</option>`).join("")}</select>`, "plt.penTip")}
      </div>
    </div>`;
}

function plotterSettings(tr: Tr): string {
  const { T, tip, row, num, check } = ph3(tr);
  return `
    <div class="menu-section-unified only-plotter">
      <h3 class="menu-trigger">✂️ ${T("plt.title")}</h3>
      <div class="menu-body rp-box">
        ${row("plt.kind", `<select id="plt-kind" class="prop-input" style="width: 150px;"><option value="cut">${T("plt.kind.cut")}</option><option value="pen">${T("plt.kind.pen")}</option></select>`, "plt.kindTip")}
        ${row("plt.format", `<select id="plt-format" class="prop-input" style="width: 150px;"><option value="hpgl">${T("plt.format.hpgl")}</option><option value="gcode">${T("plt.format.gcode")}</option></select>`, "plt.formatTip")}
        ${row("plt.speed", num("plt-speed", "1", "0", "2000"), "plt.speedTip")}
        <div class="plt-cut">
          ${row("plt.knifeOffset", num("plt-knife", "0.05", "0", "5"), "plt.knifeOffsetTip")}
          ${row("plt.overcut", num("plt-overcut", "0.5", "0", "20"), "plt.overcutTip")}
          ${row("plt.swivel", num("plt-swivel", "5", "0", "180", "none"), "plt.swivelTip")}
          ${check("plt-turn", "plt.turn", "plt.turnTip")}
        </div>
        ${check("plt-inner", "plt.innerFirst", "plt.innerFirstTip")}
        ${check("plt-optimize", "cam.optOrder", "cam.optOrderTip")}
        ${check("plt-join", "plt.join", "plt.joinTip")}
        ${check("plt-mirror", "plt.mirror", "plt.mirrorTip")}
        ${check("plt-swap", "plt.swap", "plt.swapTip")}
        ${check("plt-origin", "plt.origin", "plt.originTip")}
        ${check("plt-onlysel", "plt.onlySel", "plt.onlySelTip")}
        <div class="plt-gcode">
          ${row("plt.travel", num("plt-travel", "1", "0", "2000"), "plt.travelTip")}
          ${row("plt.penMode", `<select id="plt-penmode" class="prop-input" style="width: 150px;"><option value="z">${T("plt.penMode.z")}</option><option value="cmd">${T("plt.penMode.cmd")}</option></select>`, "plt.penModeTip")}
          <div class="plt-z">
            ${row("plt.zUp", num("plt-zup", "0.5", "-200", "200"), "plt.zUpTip")}
            ${row("plt.zDown", num("plt-zdown", "0.1", "-200", "200"), "plt.zDownTip")}
            ${row("plt.zFeed", num("plt-zfeed", "50", "1", "20000"))}
          </div>
          <div class="plt-cmd">
            <div class="prop-row" ${tip("plt.cmdTip")}>${T("plt.upCmd")}<textarea id="plt-upcmd" rows="1" class="prop-input" spellcheck="false" style="font-family:monospace;resize:vertical;"></textarea></div>
            <div class="prop-row" ${tip("plt.cmdTip")}>${T("plt.downCmd")}<textarea id="plt-downcmd" rows="1" class="prop-input" spellcheck="false" style="font-family:monospace;resize:vertical;"></textarea></div>
            <div class="tool-scope" style="color:var(--color-warning);">${T("plt.cmdWarn")}</div>
          </div>
          ${row("plt.dwell", num("plt-dwell", "0.05", "0", "10", "none"), "plt.dwellTip")}
        </div>
        <div style="display:flex;gap:6px;margin-top:6px;">
          <button id="plt-preview" type="button" class="btn-secondary" style="flex:1;" ${tip("plt.previewTip")}>👁 ${T("plt.preview")}</button>
          <button id="plt-save" type="button" class="btn-secondary" style="flex:1;" ${tip("plt.saveTip")}>💾 ${T("plt.save")}</button>
        </div>
        <div id="plt-result" class="tool-scope" style="white-space:pre-line;"></div>
        <div class="plt-send" style="border-top:1px solid var(--border-color);margin-top:8px;padding-top:6px;">
          <div class="prop-row" ${tip("plt.send.portTip")}>${T("plt.send.port")}<span style="display:flex;gap:4px;align-items:center;"><select id="plt-port" class="prop-input" style="width: 150px;"></select><button id="plt-ports" type="button" class="btn-secondary btn-compact" ${tip("plt.send.refreshTip")}>🔄</button></span></div>
          ${row("plt.send.baud", `<select id="plt-baud" class="prop-input" style="width: 150px;">${SEND_BAUDS.map(b => `<option value="${b}">${b}</option>`).join("")}</select>`, "plt.send.baudTip")}
          ${row("plt.send.flow", `<select id="plt-flow" class="prop-input" style="width: 150px;"><option value="software">${T("plt.send.flow.software")}</option><option value="hardware">${T("plt.send.flow.hardware")}</option><option value="none">${T("plt.send.flow.none")}</option></select>`, "plt.send.flowTip")}
          <div style="display:flex;gap:6px;margin-top:6px;">
            <button id="plt-send" type="button" class="btn-primary" style="flex:1;" ${tip("plt.send.tip")}>▶ ${T("plt.send.button")}</button>
            <button id="plt-send-stop" type="button" class="btn-secondary job-stop" ${tip("plt.send.stopTip")}>⏹ ${T("rp.stop")}</button>
          </div>
          <div id="plt-send-status" class="tool-scope"></div>
          <div class="tool-scope">${T("plt.send.note")}</div>
        </div>
        <div class="tool-scope">${T("plt.untested")}</div>
      </div>
    </div>`;
}

// ---------------------------------------------------------------------------------------------------------------------
// Fräse: Werkzeug, Arbeitsschritte, Schnittdaten, Postprozessor (toolPicker.ts, opsPanel.ts, millProfilePicker.ts, postPanel.ts)

function toolPicker(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="menu-section-unified only-mill">
      <h3 class="menu-trigger">${T("tool.section")}</h3>
      <div class="menu-body rp-box tool-picker">
        <div class="tool-pick-row">
          <span id="cam-tool-swatch" class="tool-dot tool-dot-lg"></span>
          <select id="cam-tool-select" class="prop-input" ${tip("tool.selectTip")}></select>
          <button id="cam-tool-edit" class="btn-secondary btn-icon" ${tip("tool.editTip")}>✎</button>
          <button id="cam-tool-new" class="btn-secondary btn-icon" ${tip("tool.newTip")}>＋</button>
        </div>
        <div id="cam-tool-info" class="tool-info"></div>
        <label class="prop-row needs-sel" ${tip("tool.restTip")}>${T("tool.rest")}
          <select id="cam-rest-select" class="prop-input" style="width: 140px;"></select></label>
        <div id="cam-tool-scope" class="tool-scope"></div>
        <button id="cam-assign-tools" class="btn-secondary" style="width:100%;margin-top:6px;" ${tip("ops.assignTip")}>🔧 ${T("ops.assignTitle")}</button>
      </div>
    </div>`;
}

function toolSummary(tr: Tr): string {
  const { T } = h(tr);
  return `
    <div class="menu-section-unified only-mill">
      <h3 class="menu-trigger">${T("tool.jobTools")}</h3>
      <div class="menu-body">
        <div id="cam-tool-summary" class="tool-summary"></div>
      </div>
    </div>`;
}

function opsPanel(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="menu-section-unified only-mill needs-sel">
      <h3 class="menu-trigger">${T("ops.title")}</h3>
      <div class="menu-body rp-box">
        <label class="prop-row" id="ops-for-row" style="display:none;" ${tip("ops.forTip")}>${T("ops.for")}
          <select id="ops-for" class="prop-input" style="width:170px;"></select></label>
        <div id="ops-list"></div>
        <button id="ops-add" class="btn-secondary" style="width:100%;margin-top:4px;" ${tip("ops.addTip")}>＋ ${T("ops.add")}</button>
        <div id="ops-scope" class="tool-scope"></div>
      </div>
    </div>`;
}

function millProfilePicker(tr: Tr): string {
  const { tip } = h(tr);
  return `
    <div class="needs-sel" ${tip("mprof.tip")}>
      <div class="tool-pick-row">
        <select id="mprof-select" class="prop-input" aria-label="${esc5(tr("mprof.label"))}"></select>
        <button id="mprof-manage" class="btn-secondary btn-icon" ${tip("mprof.manageTip")}>📚</button>
      </div>
      <div id="mprof-status" class="tool-scope"></div>
    </div>`;
}

function postRows(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="only-mill rp-box" id="post-box" data-unit-scope="none">
      <div class="prop-row" ${tip("post.tip")}>${T("post.label")}
        <select id="post-id" class="prop-input" style="width: 150px;">${POSTS.map(p => `<option value="${esc4(p.id)}">${esc4(p.name)}</option>`).join("")}</select>
      </div>
      <div class="prop-row" ${tip("post.unitTip")}>${T("post.unit")}
        <select id="post-unit" class="prop-input" style="width: 150px;">
          <option value="mm" data-i18n="post.unitMm">mm (G21)</option>
          <option value="inch" data-i18n="post.unitInch">inch (G20)</option>
        </select>
      </div>
      <div class="prop-row" id="post-tools-row" ${tip("post.toolsTip")}>${T("post.tools")}
        <select id="post-tools" class="prop-input" style="width: 150px;">
          <option value="table" data-i18n="post.toolsTable">Tool table</option>
          <option value="pause" data-i18n="post.toolsPause">Pause</option>
        </select>
      </div>
      <div id="post-note" class="tool-info"></div>
    </div>`;
}

// ---------------------------------------------------------------------------------------------------------------------
// Rohteil, Orte, zwei Seiten, Drehachse (stockPanel.ts, placesPanel.ts, twoSidedPanel.ts, rotaryPanel.ts)

function stockSection(tr: Tr): string {
  const { T, tip, ph } = h(tr);
  return `
    <div class="menu-section-unified not-lathe not-cut">
      <h3 class="menu-trigger">${T("stock.title")}</h3>
      <div class="menu-body rp-box">
        <div id="stock-status" class="tool-info"></div>
        <label class="prop-row" style="cursor:pointer;"><span>${T("stock.show")}</span><input type="checkbox" id="stock-show" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" ${tip("stock.skipUsedTip")}><span>${T("stock.skipUsed")}</span><input type="checkbox" id="stock-skip-used" style="width:auto;"></label>
        <div class="prop-row">${T("stock.w")}<input type="number" id="stock-w" min="1" step="10" class="prop-input"></div>
        <div class="prop-row">${T("stock.h")}<input type="number" id="stock-h" min="1" step="10" class="prop-input"></div>
        <div class="prop-row" ${tip("stock.thickTip")}>${T("stock.thick")}<input type="number" id="stock-thick" min="0" max="1000" step="0.5" class="prop-input"></div>
        <div class="prop-row" ${tip("stock.posTip")}>${T("stock.x")}<input type="number" id="stock-x" step="1" class="prop-input"></div>
        <div class="prop-row" ${tip("stock.posTip")}>${T("stock.y")}<input type="number" id="stock-y" step="1" class="prop-input"></div>
        <div class="rp-grid2">
          <button id="stock-fit" class="btn-secondary btn-compact" ${tip("stock.fitTip")}>${T("stock.fit")}</button>
          <button id="stock-reset" class="btn-secondary btn-compact" ${tip("stock.resetTip")}>${T("stock.reset")}</button>
        </div>
        <button id="stock-through" class="btn-secondary btn-compact only-mill" ${tip("stock.throughTip")}>${T("stock.through")}</button>
        <div class="prop-row" ${tip("stock.marginTip")}>${T("stock.margin")}<input type="number" id="stock-margin" min="0" step="0.5" class="prop-input"></div>
        <button id="stock-mark" class="btn-secondary btn-compact" ${tip("stock.markTip")}>✔ ${T("stock.mark")}</button>
        <div class="rp-grid2">
          <button id="stock-undo" class="btn-secondary btn-compact" ${tip("stock.undoTip")}>↶ ${T("stock.undo")}</button>
          <button id="stock-new" class="btn-secondary btn-compact" ${tip("stock.newTip")}>🆕 ${T("stock.new")}</button>
        </div>
        <div class="tool-scope">${T("stock.hint")}</div>
        <div class="prop-row" ${tip("rem.tip")}><span>${T("rem.title")}</span>
          <select id="rem-list" class="prop-input" style="width: 150px;"></select></div>
        <div class="rp-grid2">
          <button id="rem-load" class="btn-secondary btn-compact" ${tip("rem.loadTip")}>${T("rem.load")}</button>
          <button id="rem-delete" class="btn-secondary btn-compact">${T("rem.delete")}</button>
        </div>
        <div class="prop-row"><input type="text" id="rem-name" class="prop-input" maxlength="${MAX_NAME}" style="flex:1;min-width:0;width:auto;" ${ph("rem.namePh")}>
          <button id="rem-save" class="btn-secondary btn-compact" style="flex:none;width:auto;" ${tip("rem.saveTip")}>${T("rem.save")}</button></div>
      </div>
    </div>`;
}

function placesSection(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="menu-section-unified not-lathe not-ruida not-k40 not-marlin not-cut">
      <h3 class="menu-trigger">${T("place.title")}</h3>
      <div class="menu-body rp-box">
        <div class="tool-scope">${T("place.hint")}</div>
        <select id="place-list" class="prop-input" style="width:100%;"></select>
        <div id="place-info" class="tool-info" style="line-height:1.45;"></div>
        <button id="place-zero" class="btn-primary btn-compact" ${tip("place.zeroTip")}>🎯 ${T("place.zero")}</button>
        <div class="rp-grid2">
          <button id="place-new" class="btn-secondary btn-compact">➕ ${T("place.new")}</button>
          <button id="place-edit" class="btn-secondary btn-compact">${T("place.edit")}</button>
          <button id="place-jaws" class="btn-secondary btn-compact only-mill" ${tip("place.jawsTip")}>${T("place.jaws")}</button>
          <button id="place-del" class="btn-secondary btn-compact">${T("rem.delete")}</button>
        </div>
      </div>
    </div>`;
}

function twoSidedSection(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="menu-section-unified only-mill">
      <h3 class="menu-trigger">${T("two.title")}</h3>
      <div class="menu-body rp-box">
        <div id="two-status" class="tool-info"></div>
        <button id="two-setup" class="btn-secondary btn-compact" ${tip("two.setupTip")}>⇄ ${T("two.setup")}</button>
        <div id="two-tools" style="display:none;flex-direction:column;gap:6px;">
          <div class="rp-grid2">
            <button id="two-show-front" class="btn-secondary btn-compact" ${tip("two.sideTip")}>${T("two.front")}</button>
            <button id="two-show-back" class="btn-secondary btn-compact" ${tip("two.sideTip")}>${T("two.back")}</button>
          </div>
          <button id="two-copy" class="btn-secondary btn-compact" ${tip("two.copyTip")}>⧉ ${T("two.copy")}</button>
          <button id="two-move" class="btn-secondary btn-compact" ${tip("two.moveTip")}>➜ ${T("two.move")}</button>
          <button id="two-through" class="btn-secondary btn-compact" ${tip("two.throughTip")}>⤓ ${T("two.through")}</button>
          <button id="two-check" class="btn-secondary btn-compact" ${tip("two.checkTip")}>✔ ${T("two.check")}</button>
        </div>
        <div class="tool-scope">${T("two.hint")}</div>
      </div>
    </div>`;
}

function rotarySection(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="menu-section-unified not-plasma not-lathe not-plotter">
      <h3 class="menu-trigger">⟳ ${T("rot.title")}</h3>
      <div class="menu-body rp-box">
        <label class="prop-row" style="cursor:pointer;" ${tip("rot.onTip")}><span>${T("rot.on")}</span><input type="checkbox" id="rot-on" style="width:auto;"></label>
        <div id="rot-body">
          <label class="prop-row" ${tip("rot.alongTip")}>${T("rot.along")}
            <select id="rot-along" class="prop-input" style="width:auto;"><option value="x">${T("rot.along.x")}</option><option value="y">${T("rot.along.y")}</option></select></label>
          <label class="prop-row" ${tip("rot.axisTip")}>${T("rot.axis")}
            <select id="rot-axis" class="prop-input" style="width:auto;"><option value="y" id="rot-axis-port">${T("rot.axis.y")}</option><option value="a">${T("rot.axis.a")}</option></select></label>
          <label class="prop-row only-laser">${T("rot.kind")}
            <select id="rot-kind" class="prop-input" style="width:auto;"><option value="roller">${T("rot.kind.roller")}</option><option value="chuck">${T("rot.kind.chuck")}</option></select></label>
          <label class="prop-row" ${tip("rot.shapeTip")}>${T("rot.shape")}
            <select id="rot-shape" class="prop-input" style="width:auto;">
              ${["round", "rect", "poly", "cone"].map(v => `<option value="${v}">${T("rot.shape." + v)}</option>`).join("")}</select></label>
          <div class="prop-row rot-only-round" ${tip("rot.diaTip")}>${T("rot.dia")}<input type="number" id="rot-dia" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-rect">${T("rot.width")}<input type="number" id="rot-w" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-rect">${T("rot.height")}<input type="number" id="rot-h" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-poly">${T("rot.sides")}<input type="number" id="rot-sides" min="3" max="12" step="1" class="prop-input"></div>
          <div class="prop-row rot-only-poly" ${tip("rot.flatsTip")}>${T("rot.flats")}<input type="number" id="rot-flats" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-cone">${T("rot.d0")}<input type="number" id="rot-d0" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-cone">${T("rot.d1")}<input type="number" id="rot-d1" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-cone">${T("rot.coneLen")}<input type="number" id="rot-len" min="1" step="1" class="prop-input"></div>
          <div class="prop-row only-laser" id="rot-roller-row" ${tip("rot.rollerTip")}>${T("rot.roller")}<input type="number" id="rot-roller" min="1" step="0.1" class="prop-input"></div>
          <div class="prop-row" id="rot-mpr-row" ${tip("rot.mprTip")}><span id="rot-mpr-label">${T("rot.mpr")}</span><input type="number" id="rot-mpr" min="0.1" step="0.1" class="prop-input"></div>
          <label class="prop-row" style="cursor:pointer;" ${tip("rot.reverseTip")}><span>${T("rot.reverse")}</span><input type="checkbox" id="rot-reverse" style="width:auto;"></label>
          <div class="tool-info" id="rot-info"></div>
          <div class="rot-check" id="rot-check"></div>
          <button id="rot-preview" class="btn-secondary btn-compact">🧊 ${T("rot.preview")}</button>
          <div class="tool-scope only-laser" id="rot-hint">${T("rot.hint")}</div>
          <div class="tool-scope only-mill" id="rot-millhint">${T("rot.millHint")}</div>
          <div class="tool-scope" id="rot-shapehint"></div>
        </div>
      </div>
    </div>`;
}

// ---------------------------------------------------------------------------------------------------------------------
// Reiter Maschine: Endschalter-Lampen, Koordinatensystem, Makros, Spindel, Antasten, Werkzeugwechsel, Werkstatt
// (pinLeds.ts, wcsPanel.ts, macroPanel.ts, spindlePanel.ts, probePanel.ts, xyProbePanel.ts, toolChangeDialog.ts, workshopPanel.ts)

function pinLeds(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="pin-leds not-ruida not-k40" id="pin-leds">
      <div class="pin-row" id="pin-row-main"></div>
      <div class="pin-row pin-row-ctrl" id="pin-row-ctrl"></div>
      <div class="pin-warn" id="pin-warn" style="display:none;"></div>
      <button id="pin-m119" class="btn-secondary btn-compact only-marlin" ${tip("pin.m119Tip")}>🔍 ${T("pin.m119")}</button>
      <div class="pin-test-warn" id="pin-test-warn" style="display:none;"></div>
      <button id="pin-test" class="btn-secondary btn-compact not-marlin" ${tip("pin.testTip")}>🧪 ${T("pin.test")}</button>
    </div>`;
}

function wcsRow(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="m-wcs not-ruida not-k40 not-marlin" ${tip("wcs.tip")}>
      <label for="m-wcs-sel">${T("wcs.label")}</label>
      <select id="m-wcs-sel" disabled>
        <option value="">—</option>
        ${WCS_LIST.map(w => `<option value="${w}">${w}</option>`).join("")}
      </select>
      <button id="m-wcs-zero" class="btn-secondary" disabled ${tip("wcs.zeroTip")}>${T("wcs.zero")}</button>
    </div>`;
}

function macroPanel(tr: Tr): string {
  const { T, tip } = h(tr);
  return `
    <div class="menu-section-unified not-ruida not-k40" id="macro-section">
      <h3 class="menu-trigger">${T("macro.section")}</h3>
      <div class="menu-body rp-box">
        <div id="macro-buttons" class="m-btn-grid"></div>
        <div id="macro-empty" class="dlg-hint">${T("macro.empty")}</div>
        <button id="macro-edit" class="btn-secondary btn-compact" ${tip("macro.editTip")}>✎ ${T("macro.edit")}</button>
      </div>
    </div>`;
}

/** s: ovMin, ovMax (Grenzen der Regler aus machine.ts) */
function spindlePanel(tr: Tr, s: S): string {
  const { T, tip } = h(tr);
  const slider = (id: string) =>
    `<input type="range" id="${id}" class="ov-slider" min="${s.ovMin}" max="${s.ovMax}" step="1" value="100" list="ov-ticks">`;
  return `
    <div class="menu-section-unified not-ruida not-k40" id="spindle-section">
      <h3 class="menu-trigger"><span class="mill-lathe">${T("sp.titleMill")}</span><span class="only-laser">${T("sp.titleLaser")}</span><span class="only-plasma">${T("sp.titlePlasma")}</span></h3>
      <div class="menu-body rp-box">
        <datalist id="ov-ticks"><option value="50"></option><option value="100"></option><option value="150"></option></datalist>

        <!-- ===== Fräse: Spindel ===== -->
        <div class="mill-lathe sp-block">
          <div class="sp-state-row"><span id="sp-state" class="sp-state sp-off">${T("sp.off")}</span><span id="sp-max" class="sp-max"></span></div>
          <div class="prop-row" ${tip("sp.rpmTip")}>${T("sp.rpm")}<input type="number" id="sp-rpm" min="0" step="100" class="prop-input"></div>
          <div class="rp-grid2 sp-dir">
            <label ${tip("sp.cwTip")}><input type="radio" name="sp-dir" value="M3" checked> ↻ ${T("sp.cw")}</label>
            <label ${tip("sp.ccwTip")}><input type="radio" name="sp-dir" value="M4"> ↺ ${T("sp.ccw")}</label>
          </div>
          <label class="prop-row sp-invert" style="cursor:pointer;" ${tip("sp.invertTip")}><span>${T("sp.invert")}</span><input type="checkbox" id="sp-invert" style="width:auto;"></label>
          <div class="sp-btns">
            <button id="sp-on" class="btn-primary" ${tip("sp.onTip")}>▶ ${T("sp.on")}</button>
            <button id="sp-off" class="btn-secondary sp-stop" ${tip("sp.offTip")}>■ ${T("sp.offBtn")}</button>
          </div>
        </div>

        <!-- ===== Laser: Testschuss ===== -->
        <div class="only-laser sp-block">
          <div class="prop-row" ${tip("lf.powerTip")}>${T("lf.power")}<input type="number" id="lf-power" min="0.1" max="100" step="0.5" class="prop-input"></div>
          <div class="prop-row" ${tip("lf.maxTip")}>${T("lf.max")}<input type="number" id="lf-max" min="1" max="30" step="1" class="prop-input"></div>
          <button id="lf-fire" class="btn-secondary sp-fire" ${tip("lf.fireTip")}>🔴 ${T("lf.fire")}</button>
          <div class="tool-scope">${T("lf.safety")}</div>
        </div>

        <!-- ===== Plasma: THC + Brenner-Test ===== -->
        <div class="only-plasma sp-block">
          <div class="sp-state-row"><span id="thc-state" class="sp-state sp-off"></span></div>
          <div class="sp-btns">
            <button id="thc-on" class="btn-secondary" ${tip("thc.onTip")}>${T("thc.on")}</button>
            <button id="thc-off" class="btn-secondary" ${tip("thc.offTip")}>${T("thc.off")}</button>
          </div>
          <div class="sp-pilot">
            <div class="prop-row" ${tip("pl.pilotTimeTip")}>${T("pl.pilotTime")}<input type="number" id="pl-pilot-time" min="0.2" max="2" step="0.1" class="prop-input"></div>
            <button id="pl-pilot" class="btn-secondary sp-fire" ${tip("pl.pilotTip")}>✨ ${T("pl.pilot")}</button>
          </div>
          <button id="pl-fire" class="btn-secondary sp-fire" ${tip("pl.fireTip")}>⚡ ${T("pl.fire")}</button>
          <div id="thc-manual-hint" class="tool-scope"></div>
        </div>

        <!-- ===== Overrides ===== -->
        <div class="sp-ov-title">${T("m.overrides")}</div>
        <div class="m-ov-row"><span>${T("m.ovFeed")}</span>
          <button class="btn-secondary btn-icon" data-rt="feedMinus10">−</button>
          <button class="btn-secondary m-ov-val" data-rt="feed100" id="ov-feed-val" ${tip("m.ovResetTip")}>100%</button>
          <button class="btn-secondary btn-icon" data-rt="feedPlus10">+</button></div>
        ${slider("ov-feed-slider")}
        <div class="not-plasma not-marlin">
          <div class="m-ov-row"><span><span class="mill-lathe">${T("sp.ovSpindle")}</span><span class="only-laser">${T("sp.ovPower")}</span></span>
            <button class="btn-secondary btn-icon" data-rt="spindleMinus10">−</button>
            <button class="btn-secondary m-ov-val" data-rt="spindle100" id="ov-spindle-val" ${tip("m.ovResetTip")}>100%</button>
            <button class="btn-secondary btn-icon" data-rt="spindlePlus10">+</button></div>
          ${slider("ov-spindle-slider")}
        </div>
        <div class="m-ov-row not-marlin"><span>${T("m.ovRapid")}</span>
          <button class="btn-secondary m-ov-small" data-rt="rapid25">25%</button>
          <button class="btn-secondary m-ov-small" data-rt="rapid50">50%</button>
          <button class="btn-secondary m-ov-small" data-rt="rapid100" id="ov-rapid-val">100%</button></div>
        <div class="tool-scope">${T("sp.ovHint")}</div>
      </div>
    </div>`;
}

/** s: xyProbe, tcSettings (die beiden Teil-Abschnitte, fertig gebaut) */
function probePanel(tr: Tr, s: S): string {
  const { T, tip } = h(tr);
  // unit "mm": Länge ohne Einheit in der Beschriftung (mit "(mm)" im Text stellt sich das Feld von selbst um, siehe unitFields.ts)
  const num = (id: string, key: string, step = "0.1", min = "", unit = "") =>
    `<div class="prop-row" ${tip(key + "Tip")}>${T(key)}<input type="number" id="${id}" step="${step}" ${min ? `min="${min}"` : ""} ${unit ? `data-unit="${unit}"` : ""} class="prop-input"></div>`;
  return `
    <div class="menu-section-unified only-mill not-ruida not-k40 not-marlin" id="probe-section">
      <h3 class="menu-trigger">${T("pr.title")}</h3>
      <div class="menu-body rp-box">
        <div class="pr-sub">${T("pr.plateTitle")}</div>
        <div class="pr-live" id="pr-live" ${tip("pr.liveTip")}></div>
        ${num("pr-plate", "pr.plate", "0.01", "0")}
        <button id="pr-plate-go" class="btn-secondary" ${tip("pr.plateGoTip")}>⊥ ${T("pr.plateGo")}</button>

        ${s.xyProbe}

        <div class="pr-sub">${T("pr.sensorTitle")}</div>
        <div class="rp-grid2">
          ${num("pr-sx", "pr.sx", "0.1", "", "mm")}
          ${num("pr-sy", "pr.sy", "0.1", "", "mm")}
        </div>
        <button id="pr-here" class="btn-secondary btn-compact" ${tip("pr.hereTip")}>📍 ${T("pr.here")}</button>
        ${num("pr-sensorh", "pr.sensorH", "0.01")}
        ${num("pr-material", "pr.material", "0.1", "0")}
        <div id="pr-result" class="tool-scope"></div>
        <button id="pr-sensor-go" class="btn-secondary" ${tip("pr.sensorGoTip")}>📏 ${T("pr.sensorGo")}</button>

        <div class="pr-sub">${T("hm.title")}</div>
        <div class="rp-grid2">
          ${num("pr-mx", "hm.mx", "1", "1", "mm")}
          ${num("pr-my", "hm.my", "1", "1", "mm")}
          ${num("pr-mnx", "hm.mnx", "1", "2")}
          ${num("pr-mny", "hm.mny", "1", "2")}
        </div>
        ${num("pr-hop", "hm.hop", "0.5", "1", "mm")}
        <label class="prop-row" style="cursor:pointer;" ${tip("hm.mzeroTip")}>${T("hm.mzero")}<input type="checkbox" id="pr-mzero" style="width:auto;"></label>
        <button id="pr-map-go" class="btn-secondary" ${tip("hm.goTip")}>🗺 ${T("hm.go")}</button>
        <canvas id="pr-map-view" width="220" height="70" style="width:100%;height:70px;display:none;border-radius:4px;margin-top:4px;"></canvas>
        <div id="pr-map-info" class="tool-scope"></div>
        <label class="prop-row" style="cursor:pointer;" ${tip("hm.useTip")}>${T("hm.use")}<input type="checkbox" id="pr-map-use" style="width:auto;"></label>
        <button id="pr-map-clear" class="btn-secondary btn-compact">🗑 ${T("hm.clear")}</button>

        <details class="pr-more"><summary>${T("pr.more")}</summary>
          ${num("pr-travel", "pr.travel", "1", "1")}
          ${num("pr-fast", "pr.fast", "10", "10")}
          ${num("pr-slow", "pr.slow", "1", "1")}
          ${num("pr-lift", "pr.lift", "1", "0")}
        </details>
        ${s.tcSettings}
        <div class="tool-scope">${T("pr.hint")}</div>
      </div>
    </div>`;
}

function xyProbe(tr: Tr): string {
  const { T, tip } = h(tr);
  const num = (id: string, key: string, step: string, min?: number) =>
    `<div class="prop-row" id="${id}-row" ${tip(key + "Tip")}>${T(key)}<input type="number" id="${id}" data-unit="mm" step="${step}" ${min === undefined ? "" : `min="${min}"`} class="prop-input"></div>`;
  return `
    <div class="pr-sub">${T("xyp.title")}</div>
    <div class="xyp-kinds" role="group">${XYP_KINDS.map(k => `<button type="button" class="btn-secondary btn-compact xyp-kind" data-kind="${k}" ${tip("xyp.kind." + k + "Tip")}>${XYP_ICON[k]} ${T("xyp.kind." + k)}</button>`).join("")}</div>
    <div id="xyp-draw" class="xyp-draw"></div>
    <div class="tool-scope" id="xyp-hint"></div>
    ${num("xyp-tip", "xyp.tip", "0.01", 0)}
    ${num("xyp-side", "xyp.side", "0.01", 0)}
    ${num("xyp-search", "xyp.search", "1", XY_LIMITS.search[0])}
    ${num("xyp-along", "xyp.along", "1", XY_LIMITS.along[0])}
    <div class="rp-grid2">${num("xyp-vx", "xyp.vx", "1")}${num("xyp-vy", "xyp.vy", "1")}</div>
    <button id="xyp-go" class="btn-secondary" ${tip("xyp.goTip")}>⊕ ${T("xyp.go")}</button>
    <div id="xyp-result" class="tool-scope"></div>
    <button id="xyp-reset" class="btn-secondary btn-compact" style="display:none;">↺ ${T("xyp.reset")}</button>`;
}

function tcSettings(tr: Tr): string {
  const { T, tip } = h(tr);
  // unit "mm": Länge ohne Einheit in der Beschriftung (mit "(mm)" im Text stellt sich das Feld von selbst um, siehe unitFields.ts)
  const num = (id: string, key: string, step = "0.1", min = "", unit = "") =>
    `<div class="prop-row" ${tip(key + "Tip")}>${T(key)}<input type="number" id="${id}" step="${step}" ${min ? `min="${min}"` : ""} ${unit ? `data-unit="${unit}"` : ""} class="prop-input"></div>`;
  return `
        <div class="pr-sub">${T("tc.title")}</div>
        <div class="prop-row" ${tip("tc.modeTip")}>${T("tc.mode")}<select id="tc-mode" class="prop-input" style="width:auto;">
          <option value="0">${T("tc.mode0")}</option><option value="1">${T("tc.mode1")}</option><option value="2">${T("tc.mode2")}</option></select></div>
        <div class="prop-row" ${tip("tc.liftTip")}>${T("tc.lift")}<select id="tc-lift" class="prop-input" style="width:auto;">
          <option value="3">${T("tc.lift3")}</option><option value="1">${T("tc.lift1")}</option><option value="0">${T("tc.lift0")}</option><option value="2">${T("tc.lift2")}</option></select></div>
        <div id="tc-workz-row">${num("tc-workz", "tc.workZ", "1", "0")}</div>
        <div id="tc-safe-row">${num("tc-safe", "tc.safe", "0.5", "", "mm")}</div>
        ${num("tc-feed", "tc.feed", "100", "100")}
        <div id="tc-auto">
          ${num("tc-travel", "tc.travel", "1", "1")}
          <div id="tc-sensor-only">${num("tc-sz", "tc.sz", "0.5", "", "mm")}</div>
          <div class="prop-row" ${tip("tc.posTip")}>${T("tc.pos")}<select id="tc-pos" class="prop-input" style="width:auto;">
            <option value="0">${T("tc.pos0")}</option><option value="1">${T("tc.pos1")}</option></select></div>
          <div id="tc-pos-box">
            <div class="rp-grid2">${num("tc-x", "tc.x", "0.1", "", "mm")}${num("tc-y", "tc.y", "0.1", "", "mm")}</div>
            <button id="tc-here" class="btn-secondary btn-compact" ${tip("tc.hereTip")}>📍 ${T("tc.here")}</button>
          </div>
          <div class="tool-scope" id="tc-reuse"></div>
          <div id="tc-ref-box">
            <div class="tool-scope" id="tc-ref"></div>
            <button id="tc-ref-go" class="btn-secondary btn-compact" ${tip("tc.refGoTip")}>📏 ${T("tc.refGo")}</button>
          </div>
        </div>
        <button id="tc-mag" class="btn-secondary btn-compact only-mill" ${tip("mag.tip")}>🔧 ${T("mag.openDlg")}</button>
        <label class="prop-row" style="cursor:pointer;" ${tip("tc.m6Tip")}>${T("tc.m6")}<input type="checkbox" id="tc-m6" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" ${tip("dr.onTip")}>${T("dr.on")}<input type="checkbox" id="dr-on" style="width:auto;"></label>
        <div id="dr-box">
          ${num("dr-min", "dr.min", "5", "5")}
          <div class="tool-scope" id="dr-how"></div>
        </div>`;
}

function workshopPanel(tr: Tr): string {
  const { T, tip } = h(tr);
  const opt = (k: string) => `<option value="${k}" data-i18n="ws.preset.${k}">${esc5(tr("ws.preset." + k))}</option>`;
  return `
    <div class="menu-section-unified" id="ws-section">
      <h3 class="menu-trigger">${T("ws.title")}</h3>
      <div class="menu-body rp-box">
        <div class="tool-scope">${T("ws.intro")}</div>
        <div id="ws-list" class="ws-list"></div>
        <div class="ws-add">
          <select id="ws-preset" ${tip("ws.presetTip")}>${WS_PRESET_KEYS.map(opt).join("")}</select>
          <button id="ws-add" class="btn-secondary btn-compact">＋ ${T("ws.add")}</button>
        </div>
      </div>
    </div>`;
}

// ---------------------------------------------------------------------------------------------------------------------

/** alle Abschnitte in ihrer bisherigen TS-Fassung, dazu die Werkzeugleisten (toolbarTpl.ts) */
const SECTIONS = {
  modeSwitch, laserLayers, laserSettings, plasmaCuts, plasmaSettings, lathePanel, latheZero, plotterPen, plotterSettings,
  toolPicker, toolSummary, opsPanel, millProfilePicker, postRows, stockSection, placesSection, twoSidedSection, rotarySection,
  pinLeds, wcsRow, macroPanel, spindlePanel, probePanel, xyProbe, tcSettings, workshopPanel,
} satisfies Record<string, (tr: Tr, s: S) => string>;
export const PANELS_TS: Record<string, (tr: Tr, s: S) => string> = { ...SECTIONS, ...TOOLBAR_TS };
export type PanelName = keyof typeof SECTIONS | "leftBar" | "editorBar" | "placeButton" | `flyBtn.${string}`;

/** Teile, die nicht aus Rust kommen dürfen, wenn sie fehlen (Stopp-Knöpfe) */
const MUST: Partial<Record<PanelName, string>> = {
  spindlePanel: 'id="sp-off"',
  plotterSettings: 'id="plt-send-stop"',
};

const keyCache = new Map<PanelName, string[]>();

/** HTML eines Abschnitts: Rust zuerst, sonst die bisherige Fassung */
export function panelHtml(name: PanelName, tr: Tr, s: S = {}): string {
  try {
    let keys = keyCache.get(name);
    if (!keys) {
      keys = rustNowIfKnown<{ keys: string[] }>("ui_panel", { name, keys: true })?.keys;
      if (keys) keyCache.set(name, keys);
    }
    if (keys) {
      const tx: Record<string, string> = {};
      for (const k of keys) tx[k] = tr(k);
      const r = rustNow<{ html: string }>("ui_panel", { name, tx, s });
      const must = MUST[name];
      if (r && typeof r.html === "string" && r.html.length > 0 && (!must || r.html.includes(must))) return r.html;
    }
  } catch { /* bisherige Fassung */ }
  return PANELS_TS[name](tr, s);
}
