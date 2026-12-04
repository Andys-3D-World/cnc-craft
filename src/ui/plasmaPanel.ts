/**
 * PLASMA-BEDIENUNG RECHTS
 *
 *  - Reiter "Objekt": Liste der Plasma-Schnitte (wie die Laser-Ebenen)
 *      Klick: ausgewählte Formen bekommen diesen Schnitt (ohne Auswahl: Standard-Schnitt)
 *      Doppelklick / ✎: bearbeiten, ▲▼ Reihenfolge, ＋ neuer Schnitt
 *    Die Bahn-Korrektur (außen/innen/auf Linie) kommt vom Fräsen und gilt auch hier.
 *  - Reiter "Plasma": Maschinen-Einstellungen (Sicherheitshöhe, Z-Achse, Abtasten, Überlauf)
 *    und Höhenregelung (THC: keine / externe Box über M8/M7 / grblHAL-Plugin),
 *    Anti-Dive und kleine Löcher (ohne THC, langsamer)
 */
import { t, T, tip } from "../i18n/i18n";
import { rustDraw } from "./rustLists";
import {
  getCuts, activeCut, setActiveCut, cutForShape, getCut, cutInfo, openCutDialog, moveCut,
  plasmaSettings, setPlasmaSettings, PLASMA_CHANGED
} from "../plasmaCuts";
import { getMachineMode, MODE_CHANGED } from "../machineMode";
import { PLASMA_OPS, plasmaOpOf, SPOT_MS_MIN, SPOT_MS_MAX } from "../plasmaSpot";
import { checkpoint } from "../editor/history";
import { addPierces, loadPierces, resetPierces, setPierceLimit, PIERCES_CHANGED } from "../pierceCount";
import { ruleNow } from "../ruleCheckRust";

function state(): any { return (window as any).cncState; }
function selectedShapes(): any[] {
  const st = state();
  if (!st) return [];
  const ids = new Set(st.selectedShapeIds);
  return st.shapes.filter((s: any) => ids.has(s.id));
}
function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}

export function plasmaCutsHtml(): string {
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

export function plasmaSettingsHtml(): string {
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

let lastSig = "";

/** THC-Zeilen passend zur gewählten Art ein-/ausblenden und Hinweis setzen */
export function syncThc() {
  const m = plasmaSettings.thc;
  document.querySelectorAll<HTMLElement>(".thc-ext").forEach(e => { e.style.display = m === "external" ? "" : "none"; });
  document.querySelectorAll<HTMLElement>(".thc-hal").forEach(e => { e.style.display = m === "grblhal" ? "" : "none"; });
  const h = document.getElementById("thc-hint");
  if (h) h.textContent = t("thc.hint." + m, { out: plasmaSettings.thcOut });
  window.dispatchEvent(new CustomEvent("cnc-thc-changed"));
}

export function initPlasmaPanel(redraw: () => void, log: (s: string) => void = () => {}) {
  const list = document.getElementById("plasma-cut-list");
  let lastClick = { id: "", time: 0 };
  const edit = (id: string) => {
    const cut = getCut(id);
    if (cut) openCutDialog(cut, () => { refreshPlasmaPanel(true); redraw(); });
  };
  list?.addEventListener("click", (e) => {
    const target = e.target as HTMLElement;
    const row = target.closest("[data-cut-id]") as HTMLElement | null;
    if (!row) return;
    const id = row.dataset.cutId!;
    const act = (target.closest("[data-act]") as HTMLElement | null)?.dataset.act;
    if (act === "edit") { edit(id); return; }
    if (act === "up") { moveCut(id, -1); return; }
    if (act === "down") { moveCut(id, 1); return; }
    const now = performance.now();
    if (lastClick.id === id && now - lastClick.time < 450) { lastClick = { id: "", time: 0 }; edit(id); return; }
    lastClick = { id, time: now };
    const shapes = selectedShapes();
    if (shapes.length) shapes.forEach(s => { s.plasmaCutId = id; });
    else setActiveCut(id);
    refreshPlasmaPanel(true);
    redraw();
  });

  document.getElementById("plasma-cut-new")?.addEventListener("click", () => {
    openCutDialog(null, (cut) => {
      if (!cut) return;
      const shapes = selectedShapes();
      if (shapes.length) shapes.forEach(s => { s.plasmaCutId = cut.id; });
      refreshPlasmaPanel(true);
      redraw();
    });
  });

  // ---- Einstellungen ----
  const bindNum = (id: string, key: "safeZ" | "probeOffset" | "probeDist" | "overcut" | "antiDive" | "smallHole" | "holeSpeed" | "spotMax" | "spotTime" | "probeSkip") => {
    const el = document.getElementById(id) as HTMLInputElement | null;
    if (!el) return;
    el.value = String(plasmaSettings[key]);
    el.addEventListener("change", () => { setPlasmaSettings({ [key]: parseFloat(el.value) }); el.value = String(plasmaSettings[key]); redraw(); });
  };
  const bindCheck = (id: string, key: "useZ" | "probe" | "avoidCut" | "optimizeOrder" | "spread") => {
    const el = document.getElementById(id) as HTMLInputElement | null;
    if (!el) return;
    el.checked = plasmaSettings[key];
    el.addEventListener("change", () => { setPlasmaSettings({ [key]: el.checked }); syncEnabled(); });
  };
  const syncEnabled = () => {
    const z = plasmaSettings.useZ;
    ["plasma-safez", "plasma-probe", "plasma-probe-offset", "plasma-probe-dist", "plasma-probe-skip"].forEach(id => {
      const el = document.getElementById(id) as HTMLInputElement | null;
      if (el) el.disabled = !z || (id.startsWith("plasma-probe-") && !plasmaSettings.probe);
    });
  };
  bindNum("plasma-safez", "safeZ");
  bindNum("plasma-probe-offset", "probeOffset");
  bindNum("plasma-probe-dist", "probeDist");
  bindNum("plasma-overcut", "overcut");
  bindNum("plasma-probe-skip", "probeSkip");
  bindCheck("plasma-spread", "spread");
  bindCheck("plasma-usez", "useZ");
  bindCheck("plasma-probe", "probe");
  bindCheck("plasma-avoid", "avoidCut");
  bindCheck("plasma-order", "optimizeOrder");
  bindNum("plasma-antidive", "antiDive");
  bindNum("plasma-smallhole", "smallHole");
  bindNum("plasma-holespeed", "holeSpeed");
  bindNum("plasma-spotmax", "spotMax");
  bindNum("plasma-spottime", "spotTime");
  // Bearbeitung der gewählten Formen: automatisch / schneiden / ankörnen / auslassen
  const opSel = document.getElementById("plasma-op") as HTMLSelectElement | null;
  opSel?.addEventListener("change", () => {
    const shapes = selectedShapes();
    if (!shapes.length || !PLASMA_OPS.includes(opSel.value as any)) return;
    for (const s of shapes) { if (opSel.value === "auto") delete s.plasmaOp; else s.plasmaOp = opSel.value; }
    refreshPlasmaPanel(true);
    redraw();
    checkpoint();
  });
  const bindSel = (id: string, key: "thc" | "thcOut") => {
    const el = document.getElementById(id) as HTMLSelectElement | null;
    if (!el) return;
    el.value = plasmaSettings[key];
    el.addEventListener("change", () => { setPlasmaSettings({ [key]: el.value } as any); el.value = plasmaSettings[key]; syncThc(); });
  };
  bindSel("plasma-thc", "thc");
  bindSel("plasma-thc-out", "thcOut");
  syncEnabled();
  syncThc();
  window.addEventListener("cnc-language-changed", syncThc);

  // Einstellungen von woanders geändert (Bibliothek, Import): Felder nachziehen
  const syncFields = () => {
    const nums: [string, keyof typeof plasmaSettings][] = [["plasma-safez", "safeZ"], ["plasma-probe-offset", "probeOffset"], ["plasma-probe-dist", "probeDist"], ["plasma-overcut", "overcut"],
      ["plasma-antidive", "antiDive"], ["plasma-smallhole", "smallHole"], ["plasma-holespeed", "holeSpeed"], ["plasma-spotmax", "spotMax"], ["plasma-spottime", "spotTime"], ["plasma-probe-skip", "probeSkip"], ["plasma-thc", "thc"], ["plasma-thc-out", "thcOut"]];
    for (const [id, key] of nums) {
      const el = document.getElementById(id) as HTMLInputElement | null;
      if (el && document.activeElement !== el) el.value = String(plasmaSettings[key]);
    }
    const uz = document.getElementById("plasma-usez") as HTMLInputElement | null;
    const pr = document.getElementById("plasma-probe") as HTMLInputElement | null;
    if (uz) uz.checked = plasmaSettings.useZ;
    if (pr) pr.checked = plasmaSettings.probe;
    const av = document.getElementById("plasma-avoid") as HTMLInputElement | null;
    if (av) av.checked = plasmaSettings.avoidCut;
    const or = document.getElementById("plasma-order") as HTMLInputElement | null;
    if (or) or.checked = plasmaSettings.optimizeOrder;
    const sp = document.getElementById("plasma-spread") as HTMLInputElement | null;
    if (sp) sp.checked = plasmaSettings.spread;
    syncEnabled();
    syncThc();
  };
  // ---- Einstiche seit dem Düsenwechsel (pierceCount.ts) ----
  const showPierces = () => {
    const p = loadPierces(), c = document.getElementById("pierce-count"), l = document.getElementById("pierce-limit") as HTMLInputElement | null;
    if (c) { c.textContent = String(p.count); c.style.color = p.limit > 0 && p.count >= p.limit ? "var(--color-warning)" : ""; }
    if (l && document.activeElement !== l) l.value = String(p.limit);
  };
  document.getElementById("pierce-reset")?.addEventListener("click", () => {
    if (window.confirm(t("pierce.confirm", { n: loadPierces().count }))) resetPierces();
  });
  (document.getElementById("pierce-limit") as HTMLInputElement | null)?.addEventListener("change", e => setPierceLimit(parseFloat((e.target as HTMLInputElement).value)));
  window.addEventListener(PIERCES_CHANGED, showPierces);
  window.addEventListener("cnc-job-done", (e: Event) => {
    const d = (e as CustomEvent).detail || {};
    if (d.simulated || d.mode !== "plasma" || !Array.isArray(d.lines)) return;
    const from = d.from || 0, to = d.aborted ? d.line : d.lines.length;
    // Zündungen zählen: nur Rust (WebAssembly); ohne brauchbare Antwort wird nichts gezählt
    const most = Math.max(0, Math.min(d.lines.length, to) - Math.max(0, from));
    const n = ruleNow(["countPierces", d.lines, from, to], 0, r => Number.isInteger(r) && r >= 0 && r <= most);
    const reached = addPierces(n);
    if (n) log(t("pierce.job", { n, total: loadPierces().count }));
    if (reached) log(t("pierce.reached", { n: loadPierces().limit }));
  });
  showPierces();
  window.addEventListener(PLASMA_CHANGED, () => { syncFields(); refreshPlasmaPanel(true); });
  window.addEventListener(MODE_CHANGED, () => refreshPlasmaPanel(true));
  window.addEventListener("cnc-language-changed", () => refreshPlasmaPanel(true));
  refreshPlasmaPanel(true);
}

export function refreshPlasmaPanel(force = false) {
  const list = document.getElementById("plasma-cut-list");
  const st = state();
  if (!list || !st) return;
  if (getMachineMode() !== "plasma" && !force) return;
  const sig = st.selectedShapeIds.join(",") + "|" + st.shapes.length + "|"
    + st.shapes.map((s: any) => (s.plasmaCutId || "") + (s.plasmaOp || "")).join(",") + "|" + (activeCut?.id || "");
  if (!force && sig === lastSig) return;
  lastSig = sig;

  const shapes = selectedShapes();
  const selCuts = new Set(shapes.map(s => cutForShape(s)?.id));
  const counts = new Map<string, number>();
  for (const s of st.shapes) { const c = cutForShape(s); if (c) counts.set(c.id, (counts.get(c.id) || 0) + 1); }
  const cuts = getCuts();
  // Schalter „Rust“: die Zeilen zeichnet src-ui/jobw.rs; Klicks bleiben hier (data-cut-id, data-act)
  const drawn = rustDraw("mount_layer_rows", list, {
    kind: "cut", up: t("laser.upTip"), down: t("laser.downTip"), edit: t("plasma.editTip"),
    rows: cuts.map(c => ({
      id: c.id, sel: selCuts.has(c.id), tip: t(shapes.length ? "plasma.rowTipAssign" : "plasma.rowTipDefault"), color: c.color,
      mark: "", name: c.name, def: activeCut && activeCut.id === c.id ? t("laser.default") : "",
      info: cutInfo(c), count: String(counts.get(c.id) || ""),
    })),
  });
  if (!drawn) list.innerHTML = cuts.map((c, i) => `
    <div class="ll-row${selCuts.has(c.id) ? " sel" : ""}" data-cut-id="${c.id}" data-tip="${esc(t(shapes.length ? "plasma.rowTipAssign" : "plasma.rowTipDefault"))}">
      <span class="ll-swatch" style="background:${c.color}"></span>
      <span class="ll-text">
        <span class="ll-name">${esc(c.name)}${activeCut && activeCut.id === c.id ? ` <em class="ll-def">${esc(t("laser.default"))}</em>` : ""}</span>
        <span class="ll-info">${esc(cutInfo(c))}</span>
      </span>
      <span class="ll-count">${counts.get(c.id) || ""}</span>
      <span class="ll-btns">
        <button data-act="up" ${i === 0 ? "disabled" : ""} data-tip="${esc(t("laser.upTip"))}">▲</button>
        <button data-act="down" ${i === cuts.length - 1 ? "disabled" : ""} data-tip="${esc(t("laser.downTip"))}">▼</button>
        <button data-act="edit" data-tip="${esc(t("plasma.editTip"))}">✎</button>
      </span>
    </div>`).join("");
  const scope = document.getElementById("plasma-cut-scope");
  if (scope) scope.textContent = shapes.length ? t("plasma.scopeSelection", { n: shapes.length }) : t("plasma.scopeDefault");
  const opRow = document.getElementById("plasma-op-row"), opSel = document.getElementById("plasma-op") as HTMLSelectElement | null;
  if (opRow && opSel) {
    opRow.style.display = shapes.length ? "" : "none";
    const ops = new Set(shapes.map(plasmaOpOf));
    opSel.value = ops.size === 1 ? [...ops][0] : "";
  }
}
