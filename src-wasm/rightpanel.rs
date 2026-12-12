//! GERÜST DER RECHTEN SEITE (Job-Leiste, Reiter Objekt/Auftrag/Maschine mit Unter-Reitern, Konsole) als HTML (tests/rightPanelRust.test.ts).
//!
//! Läuft im Rechen-Modul (src-wasm), das beim Start vor dem Aufbau der Oberfläche geladen ist: Stopp, Start und die
//! Fahr-Knöpfe stehen damit sofort da, ohne auf das größere Fenster-Modul (src-ui) zu warten. Die Knöpfe bindet
//! weiterhin rightPanel.ts über ihre ids.
//!
//! Platzhalter in der Vorlage: {T:key} Text als <span data-i18n>, {t:key} Text roh (wie t() im Fenster), {tip:key}
//! und {ph:key} Hinweis/Platzhalter als Attribut, {s:name} fertiges Teil aus dem Fenster (Spindel, Antasten …).

use serde_json::{json, Map, Value};

/// Vorlage – aus rightPanel.ts übernommen, nur ${…} durch {…} ersetzt
const TPL: &str = r#"
    {s:modeSwitch}
    <div class="job-bar" id="job-bar">
      <div class="m-state-row">
        <span id="machine-state" class="m-state m-state-off">{T:m.state.Offline}</span>
        <span id="job-progress-label" class="job-label">{T:rp.noJob}</span>
        <span id="machine-fs" class="m-fs"></span>
      </div>
      <div id="machine-alarm" class="m-alarm" style="display:none;"></div>
      <div id="job-progress-track" style="height: 5px; border-radius: 3px; overflow: hidden;">
        <div id="job-progress-bar" style="height: 100%; width: 0%; transition: width 0.2s;"></div>
      </div>
      <div class="job-bar-btns">
        <button id="btn-to-machine" class="btn-primary job-main not-cut" {tip:rp.toMachineTip}>🚀 {T:rp.toMachine}</button>
        <button id="btn-job-start" class="btn-secondary not-cut">▶ {T:rp.start}</button>
        <button id="btn-job-pause" class="btn-secondary job-icon not-cut" {tip:m.pauseTip}>⏸</button>
        <!-- Schneideplotter: fester Platz über Stopp, egal welcher Reiter offen ist (verdrahtet in src-ui/plotph.rs) -->
        <button id="plt-send" type="button" class="btn-primary only-cut" {tip:plt.send.tip}>▶ {T:plt.send.button}</button>
        <button id="btn-job-stop" class="btn-secondary job-stop" {tip:rp.stopTip}>⏹ {T:rp.stop}</button>
        <button id="btn-job-resume" class="btn-secondary job-icon not-lathe not-cut" {tip:res.btnTip}>⏭</button>
        <!-- check in the controller ($C, GRBL family only): shown by src-ui/jobrun.rs, wired in src/main.ts. Last in the
             row, so Pause and Stop keep their place when it appears -->
        <button id="btn-job-check" class="btn-secondary job-icon not-cut" style="display: none;" {tip:chk.btnTip}>🔍</button>
      </div>
      <div id="plt-send-status" class="tool-scope only-cut"></div>
    </div>
    <div class="rp-tabs">
      <button class="rp-tab active" data-rp="rp-object">{T:rp.tabObject}</button>
      <button class="rp-tab" data-rp="rp-cam">{T:rp.tabJob}</button>
      <button class="rp-tab" data-rp="rp-machine">{T:rp.tabMachine}</button>
    </div>
    <!-- Unter-Reiter: welche Leiste zu sehen ist und welche Knöpfe leer wären, regelt src-ui/rpsub.rs -->
    <div class="rp-subtabs active" data-for="rp-object">
      <button class="rp-subtab active" data-sub="o-edit">{T:rp.sub.edit}</button>
      <button class="rp-subtab" data-sub="o-more">{T:rp.sub.tabs}</button>
    </div>
    <div class="rp-subtabs" data-for="rp-cam">
      <button class="rp-subtab active" data-sub="c-output">{T:rp.sub.output}</button>
      <button class="rp-subtab" data-sub="c-material">{T:rp.sub.material}</button>
      <button class="rp-subtab" data-sub="c-settings">{T:rp.sub.settings}</button>
    </div>
    <div class="rp-subtabs" data-for="rp-machine">
      <button class="rp-subtab active" data-sub="m-connect">{T:rp.sub.connect}</button>
      <button class="rp-subtab" data-sub="m-move">{T:rp.sub.move}</button>
      <button class="rp-subtab" data-sub="m-tool">{T:rp.sub.tool}</button>
      <button class="rp-subtab" data-sub="m-extra">{T:rp.sub.extra}</button>
    </div>

    <div class="rp-scroll">

      <!-- ================= REITER: OBJEKT ================= -->
      <div id="rp-object" class="rp-page active">
        <div class="rp-sub active" data-sub="o-edit">
        {s:laserLayers}
        {s:plasmaCuts}
        {s:lathePanel}
        {s:plotterPen}
        <div class="rp-nosel">{T:rp.noSel}</div>
        <div class="menu-section-unified needs-sel">
          <h3 class="menu-trigger">{T:rp.properties}</h3>
          <div class="menu-body rp-box rp-dims">
            <div class="prop-row">{T:rp.centerX}<input type="number" id="dim-x" class="prop-input"></div>
            <div class="prop-row">{T:rp.centerY}<input type="number" id="dim-y" class="prop-input"></div>
            <div class="prop-row">{T:rp.width}<input type="number" id="dim-w" class="prop-input"></div>
            <div class="prop-row">{T:rp.height}<input type="number" id="dim-h" class="prop-input"></div>
            <label class="prop-row" style="cursor: pointer;"><span>🔒 {T:rp.lockRatio}</span><input type="checkbox" id="dim-lock-ratio" checked style="width: auto;"></label>
            <div class="prop-row" {tip:rp.rotateTip}>{T:rp.rotate}<input type="number" id="dim-angle" data-unit="none" value="0" step="15" class="prop-input"></div>
          </div>
        </div>

        {s:toolPicker}

        <div class="menu-section-unified mill-plasma needs-sel">
          <h3 class="menu-trigger">{T:rp.pathMode}</h3>
          <div class="menu-body rp-grid2">
            <button id="cam-mode-part" class="btn-secondary" {tip:rp.modeOutsideTip}>🔷 {T:rp.modeOutside}</button>
            <button id="cam-mode-hole" class="btn-secondary" {tip:rp.modeInsideTip}>🕳️ {T:rp.modeInside}</button>
            <button id="cam-mode-engrave" class="btn-secondary" {tip:rp.modeOnLineTip}>✒️ {T:rp.modeOnLine}</button>
            <button id="cam-mode-pocket" class="btn-secondary" {tip:rp.modePocketTip}>🔲 {T:rp.modePocket}</button>
            <button id="cam-mode-vcarve" class="btn-secondary only-mill" {tip:rp.modeVcarveTip}>🔻 {T:rp.modeVcarve}</button>
            <button id="cam-mode-drill" class="btn-secondary only-mill" {tip:rp.modeDrillTip}>🔩 {T:rp.modeDrill}</button>
            <button id="cam-mode-face" class="btn-secondary only-mill" {tip:rp.modeFaceTip}>🪵 {T:rp.modeFace}</button>
            <button id="cam-inlay" class="btn-secondary only-mill" {tip:rp.inlayTip}>🧩 {T:rp.inlay}</button>
          </div>
        </div>

        <div class="menu-section-unified only-mill">
          <h3 class="menu-trigger">{T:rp.millParams}</h3>
          <div class="menu-body rp-box">
            {s:millProfilePicker}
            <div class="prop-row" style="color: var(--color-warning); font-weight: 700;">{T:rp.depth}<input type="number" id="dim-depth" data-unit="mm" value="-2.0" step="0.5" class="prop-input" style="border-color: var(--color-warning);"></div>
            <!-- Starthöhe (startheight.rs): oben, Boden der Tasche darunter oder eigene Tiefe -->
            <div class="prop-row" {tip:rp.startHTip}>{T:rp.startH}
              <select id="dim-start" class="prop-input" style="width: 110px;">
                <option value="" data-i18n="rp.startH.top">{t:rp.startH.top}</option>
                <option value="pocket" data-i18n="rp.startH.pocket">{t:rp.startH.pocket}</option>
                <option value="own" data-i18n="rp.startH.own">{t:rp.startH.own}</option>
              </select>
            </div>
            <div class="prop-row" id="dim-start-row" style="display:none;" {tip:rp.startHTip}>{T:rp.startHMm}<input type="number" id="dim-start-mm" value="2" min="0.05" max="500" step="0.5" class="prop-input"></div>
            <details class="rp-adv needs-sel" id="rp-adv-mill">
              <summary>{T:rp.advanced}</summary>
              <div class="rp-adv-body">
            <div class="prop-row" {tip:rp.finishTip}>{T:rp.finish}<input type="number" id="dim-finish" value="0" min="0" max="5" step="0.05" class="prop-input"></div>
            <div class="prop-row" {tip:rp.millDirTip}>{T:rp.millDir}
              <select id="dim-mill-dir" class="prop-input" style="width: 110px;">
                <option value="" data-i18n="rp.millDir.default">{t:rp.millDir.default}</option>
                <option value="climb" data-i18n="rp.millDir.climb">{t:rp.millDir.climb}</option>
                <option value="conventional" data-i18n="rp.millDir.conventional">{t:rp.millDir.conventional}</option>
              </select>
            </div>
            <label class="prop-row" style="cursor:pointer;" {tip:rp.leadTip}>{T:rp.leadIn}<input type="checkbox" id="dim-lead-in" style="width:auto;"></label>
            <label class="prop-row" style="cursor:pointer;" {tip:rp.leadTip}>{T:rp.leadOut}<input type="checkbox" id="dim-lead-out" style="width:auto;"></label>
            <div class="prop-row" id="dim-lead-opts" {tip:rp.leadTip}>{T:rp.leadSize}
              <span style="display:flex;gap:4px;align-items:center;">
                <select id="dim-lead-type" class="prop-input" style="width: 74px;">
                  <option value="arc" data-i18n="rp.leadArc">{t:rp.leadArc}</option>
                  <option value="line" data-i18n="rp.leadLine">{t:rp.leadLine}</option>
                </select>
                <input type="number" id="dim-lead-len" value="3" min="0.1" max="50" step="0.5" class="prop-input" style="width: 54px;">
              </span>
            </div>
            <!-- Trochoidal (trochoid.ts): geschlossene Formen außen/innen -->
            <label class="prop-row" style="cursor:pointer;" {tip:rp.troTip}>{T:rp.tro}<input type="checkbox" id="dim-tro" style="width:auto;"></label>
            <div id="dim-tro-opts" style="display:none;">
              <div class="prop-row" {tip:rp.troWTip}>{T:rp.troW}<input type="number" id="dim-tro-w" value="{s:troW}" min="{s:troWMin}" max="{s:troWMax}" step="5" class="prop-input"></div>
              <div class="prop-row" {tip:rp.troStepTip}>{T:rp.troStep}<input type="number" id="dim-tro-step" value="{s:troStep}" min="{s:troStepMin}" max="{s:troStepMax}" step="1" class="prop-input"></div>
              <div class="prop-row" {tip:rp.troDownTip}>{T:rp.troDown}<input type="number" id="dim-tro-down" min="0.05" max="200" step="0.5" class="prop-input" {ph:rp.troDownPh}></div>
            </div>
            <!-- Flöte (fluting.ts): offene Linien auf Linie -->
            <label class="prop-row" style="cursor:pointer;" {tip:rp.fluteTip}>{T:rp.flute}<input type="checkbox" id="dim-flute" style="width:auto;"></label>
            <div id="dim-flute-opts" style="display:none;">
              <div class="prop-row" {tip:rp.fluteInTip}>{T:rp.fluteIn}<input type="number" id="dim-flute-in" value="{s:fluteIn}" min="0" max="5000" step="1" class="prop-input"></div>
              <div class="prop-row" {tip:rp.fluteStartTip}>{T:rp.fluteStart}<input type="number" id="dim-flute-start" value="{s:fluteStart}" min="0" max="100" step="5" class="prop-input"></div>
              <div class="prop-row" {tip:rp.fluteOutTip}>{T:rp.fluteOut}<input type="number" id="dim-flute-out" value="{s:fluteOut}" min="0" max="5000" step="1" class="prop-input"></div>
              <div class="prop-row" {tip:rp.fluteEndTip}>{T:rp.fluteEnd}<input type="number" id="dim-flute-end" value="{s:fluteEnd}" min="0" max="100" step="5" class="prop-input"></div>
              <div class="prop-row" {tip:rp.fluteEaseTip}>{T:rp.fluteEase}
                <select id="dim-flute-ease" class="prop-input" style="width: 110px;">
                  <option value="smooth" data-i18n="rp.fluteSmooth">{t:rp.fluteSmooth}</option>
                  <option value="linear" data-i18n="rp.fluteLinear">{t:rp.fluteLinear}</option>
                </select>
              </div>
            </div>
              </div>
            </details>
          </div>
        </div>

        </div>
        <div class="rp-sub" data-sub="o-more">
        <div class="rp-nosel">{T:rp.noSel}</div>
        {s:opsPanel}

        <!-- Haltestege: Fräse (mit Höhe), Laser und Plasma (Werkzeug über dem Steg aus) -->
        <div class="menu-section-unified not-lathe not-plotter needs-sel">
          <h3 class="menu-trigger">{T:rp.tabsTitle}</h3>
          <div class="menu-body rp-box">
            <div class="prop-row" {tip:rp.tabsModeTip}>{T:rp.tabsMode}
              <select id="dim-tab-mode" class="prop-input" style="width: 110px;">
                <option value="auto">{T:rp.tabsAuto}</option>
                <option value="manual">{T:rp.tabsManual}</option>
              </select>
            </div>
            <div class="prop-row" {tip:rp.tabsTip}>{T:rp.tabsN}<input type="number" id="dim-tab-n" value="0" min="0" max="50" step="1" class="prop-input"></div>
            <button id="btn-tab-tool" class="btn-secondary" style="width:100%;margin:4px 0;" {tip:rp.tabsToolTip}>✋ {T:rp.tabsTool}</button>
            <div class="prop-row" {tip:rp.tabsTip}>{T:rp.tabsLen}<input type="number" id="dim-tab-w" value="5" min="0.5" step="0.5" class="prop-input"></div>
            <div class="prop-row only-mill" {tip:rp.tabsTip}>{T:rp.tabsH}<input type="number" id="dim-tab-h" value="1.5" min="0.1" step="0.5" class="prop-input"></div>
            <!-- Zwiebelhaut (onionSkin.ts): nur Fräse, nur geschlossene Formen außen/innen -->
            <div class="prop-row only-mill" id="dim-skin-row" {tip:rp.skinTip}>{T:rp.skin}
              <span style="display:flex;gap:6px;align-items:center;">
                <input type="checkbox" id="dim-skin-on" style="width:auto;">
                <input type="number" id="dim-skin-h" value="{s:skinDefault}" min="{s:skinMin}" max="{s:skinMax}" step="0.05" class="prop-input" style="width: 64px;">
              </span>
            </div>
            <label class="prop-row only-mill" id="dim-skin-cut-row" style="cursor:pointer;" {tip:rp.skinCutTip}>{T:rp.skinCut}<input type="checkbox" id="dim-skin-cut" style="width:auto;"></label>
            <div class="prop-row only-mill" id="dim-skin-feed-row" {tip:rp.skinFeedTip}>{T:rp.skinFeed}<input type="number" id="dim-skin-feed" min="{s:skinFeedMin}" step="50" class="prop-input" {ph:rp.skinAuto}></div>
          </div>
        </div>
        </div>
      </div>

      <!-- ================= REITER: AUFTRAG ================= -->
      <div id="rp-cam" class="rp-page">
        <div class="rp-sub active" data-sub="c-output">
        {s:plotterSettings}
        <div class="menu-section-unified not-cut">
          <h3 class="menu-trigger">{T:rp.gcode}</h3>
          <div class="menu-body" style="display: flex; flex-direction: column; gap: 6px;">
            <button id="btn-simulate" class="btn-secondary" {tip:rp.simulateTip}>🎬 {T:rp.simulate}</button>
            <button id="btn-cost" class="btn-secondary" {tip:cost.tip}>💶 {T:cost.button}</button>
            <button id="btn-save-gcode" class="btn-secondary" {tip:rp.saveGcodeTip}>💾 {T:rp.saveGcode}</button>
            {s:postRows}
            <button id="btn-own-lines" class="btn-secondary" {tip:glines.tip}>🧩 {T:glines.btn}</button>
            <button id="btn-save-rd" class="btn-secondary only-ruida" {tip:rd.saveTip}>💾 {T:rd.save}</button>
            <div style="display: flex; gap: 5px;">
              <button id="btn-load-gcode" class="btn-secondary" style="flex: 1;" {tip:rp.loadGcodeTip}>📂 {T:rp.loadGcode}</button>
              <button id="btn-sim-job" class="btn-secondary" {tip:rp.simJobTip}>🎬</button>
            </div>
          </div>
        </div>

        <!-- SD-Karte des Boards (sdjob.rs): nur mit einer Maschine im WLAN, sichtbar macht es src-ui/jobrun.rs -->
        <div class="menu-section-unified not-cut" id="sd-box" style="display: none;">
          <h3 class="menu-trigger">{T:card.title}</h3>
          <div class="menu-body" style="display: flex; flex-direction: column; gap: 6px;">
            <button id="btn-sd-write" class="btn-secondary" {tip:card.writeTip}>📥 {T:card.write}</button>
            <button id="btn-sd-run" class="btn-secondary" {tip:card.runTip}>▶ {T:card.run}</button>
            <p style="margin: 0; font-size: 11px; line-height: 1.4; color: var(--text-muted);">{T:card.hint}</p>
          </div>
        </div>

        <!-- start checklist (src-ui/startlist.rs): on/off, remembered; wired in src-ui/rpwire.rs -->
        <div class="menu-section-unified not-cut not-lathe">
          <h3 class="menu-trigger">{T:scl.section}</h3>
          <div class="menu-body" style="display: flex; flex-direction: column; gap: 6px;">
            <label class="prop-row" style="cursor: pointer;" {tip:scl.settingTip}><span>{T:scl.setting}</span><input type="checkbox" id="start-list-on" checked style="width: auto;"></label>
          </div>
        </div>

        {s:toolSummary}
        </div>
        <div class="rp-sub" data-sub="c-material">
        {s:stockSection}
        {s:placesSection}
        {s:twoSidedSection}
        {s:rotarySection}
        </div>
        <div class="rp-sub" data-sub="c-settings">
        {s:laserSettings}
        {s:plasmaSettings}

        <div class="menu-section-unified only-mill">
          <h3 class="menu-trigger">{T:rp.gcodeAdv}</h3>
          <div class="menu-body rp-box">
            <div class="prop-row" {tip:rp.pocketStrategyTip}>{T:rp.pocketStrategy}
              <select id="dim-pocket-strategy" class="prop-input" style="width: 90px;">
                <option value="linear" data-i18n="rp.pocketParallel">Parallel</option>
                <option value="spiral" data-i18n="rp.pocketContour">Kontur</option>
                <option value="adaptive" data-i18n="rp.pocketAdaptive">Adaptiv</option>
              </select>
            </div>
            <label class="prop-row" style="cursor:pointer;" {tip:rp.feedAdaptTip}><span>{T:rp.feedAdapt}</span><input type="checkbox" id="feed-adapt-on" style="width:auto;"></label>
            <div class="prop-row" {tip:rp.feedAdaptTip}>{T:rp.feedAdaptMin}<input type="number" id="feed-adapt-min" min="10" max="100" step="5" class="prop-input"></div>
            <label class="prop-row" style="cursor:pointer;" {tip:rp.arcFitTip}><span>{T:rp.arcFit}</span><input type="checkbox" id="arc-fit-on" style="width:auto;"></label>
            <div class="prop-row" {tip:rp.arcFitTip}>{T:rp.arcFitTol}<input type="number" id="arc-fit-tol" min="0.001" max="0.1" step="0.005" class="prop-input"></div>
          </div>
        </div>

        <div class="menu-section-unified not-cut">
          <h3 class="menu-trigger">{T:rp.origin}</h3>
          <div class="menu-body">
            <div class="rp-grid2 rp-box" style="font-size: 0.78rem;">
              <label><input type="radio" name="origin-select" value="top-left"> {T:rp.originTL}</label>
              <label><input type="radio" name="origin-select" value="top-right"> {T:rp.originTR}</label>
              <label><input type="radio" name="origin-select" value="bottom-left" checked> {T:rp.originBL}</label>
              <label><input type="radio" name="origin-select" value="bottom-right"> {T:rp.originBR}</label>
            </div>
          </div>
        </div>

        <div class="menu-section-unified">
          <h3 class="menu-trigger">{T:rp.workArea}</h3>
          <div class="menu-body rp-box">
            {s:machineLine}
            <div class="prop-row">{T:rp.bedW}<input type="number" id="bed-w" value="300" class="prop-input"></div>
            <div class="prop-row">{T:rp.bedH}<input type="number" id="bed-h" value="300" class="prop-input"></div>
            <div class="prop-row" {tip:unit.selectTip}>{T:unit.select}<select class="unit-select prop-input" style="width:auto;"><option value="mm" data-i18n="unit.mm">Millimeter (mm)</option><option value="in" data-i18n="unit.in">Zoll (in)</option></select></div>
            <button id="btn-sync-bed" class="btn-secondary btn-compact" style="font-size: 0.75rem;">🤖 {T:rp.syncBed}</button>
          </div>
        </div>
        </div>
      </div>

      <!-- ================= REITER: MASCHINE ================= -->
      <div id="rp-machine" class="rp-page">
        <div class="m-dock">
            <div class="dro">
              <div style="color: #ff5757;">X <span id="pos-x">0.00</span></div>
              <div class="not-lathe" style="color: #34d17b;">Y <span id="pos-y">0.00</span></div>
              <div style="color: var(--lt-amber, #ffc043);">Z <span id="pos-z">0.00</span></div>
              <div id="dro-unit" class="dro-unit">mm</div>
            </div>
        </div>

        <div class="rp-sub active" data-sub="m-connect">
        <div class="menu-section-unified">
          <h3 class="menu-trigger">{T:rp.connection}</h3>
          <div class="menu-body rp-box">
            <div id="m-slots" class="m-slots" style="display: none;"></div>
            <div style="display: flex; gap: 4px;">
              <select id="port-select" style="flex: 1; min-width: 0; font-size: 0.78rem; padding: 4px;" {tip:m.portTip}>
                <option value="" data-i18n="rp.scanPorts">Ports scannen...</option>
              </select>
              <button id="scan-btn" class="btn-secondary btn-icon" {tip:m.scanTip}>🔍</button>
              <button id="usb-find-btn" class="btn-secondary btn-icon not-ruida not-k40" {tip:usb.findTip}>🧭</button>
            </div>
            <div style="display: flex; gap: 4px;">
              <input type="text" id="ruida-ip" style="flex: 1; min-width: 0; font-size: 0.78rem; padding: 4px; display: none;" placeholder="192.168.1.100" {tip:m.ruidaIpTip}>
              <button id="net-find-btn" class="btn-secondary btn-icon" style="display: none;" {tip:net.findTip}>📡</button>
              <select id="baud-select" class="not-ruida not-k40" style="flex: 1; min-width: 0; font-size: 0.78rem; padding: 4px;" {tip:m.baudTip}>
                <option value="115200">115200 Baud</option>
                <option value="250000">250000 Baud</option>
                <option value="230400">230400 Baud</option>
                <option value="57600">57600 Baud</option>
                <option value="9600">9600 Baud</option>
              </select>
              <button id="connect-btn" class="btn-primary" style="flex: 1; padding: 4px; font-size: 0.8rem;">🔌 {T:rp.connect}</button>
            </div>
            <label class="prop-row not-k40" style="cursor:pointer;" {tip:conn.autoBedTip}><span>📐 {T:conn.autoBed}</span><input type="checkbox" id="conn-auto-bed" checked style="width:auto;"></label>
            <label class="prop-row not-ruida not-k40" style="cursor:pointer;" {tip:conn.autoHomeTip}><span>⌂ {T:conn.autoHome}</span><input type="checkbox" id="conn-auto-home" style="width:auto;"></label>
            <div id="net-find-list" class="net-find" style="display: none;"></div>
            <button id="wifi-setup-btn" class="btn-secondary btn-compact" style="display: none;" {tip:wifi.btnTip}>📶 {T:wifi.title}</button>
            <div id="machine-info" class="tool-scope"></div>
            {s:machineLine}
          </div>
        </div>

        <div class="menu-section-unified" id="rem-section">
          <h3 class="menu-trigger">{T:rem.title}</h3>
          <div class="menu-body rp-box">
            <div class="tool-scope">{T:rem.intro}</div>
            <label class="prop-row" style="cursor:pointer;" {tip:rem.onTip}><span>📱 {T:rem.on}</span><input type="checkbox" id="rem-on" style="width:auto;"></label>
            <div id="rem-box" class="rem-box" style="display: none;">
              <div id="rem-qr" class="rem-qr"></div>
              <div id="rem-url" class="rem-url"></div>
              <div>{T:rem.code} <b id="rem-code" class="rem-code"></b></div>
              <div class="dlg-hint">{T:rem.hint}</div>
            </div>
          </div>
        </div>

        {s:gamepadPanel}
        </div>
        <div class="rp-sub" data-sub="m-move">
        <div class="menu-section-unified">
          <h3 class="menu-trigger">{T:rp.jog}</h3>
          <div class="menu-body">
            <div id="jog-steps" style="display: flex; gap: 4px; margin-bottom: 6px;">
              <button class="btn-step" data-step="0.1">0.1</button>
              <button class="btn-step active" data-step="1">1mm</button>
              <button class="btn-step" data-step="10">10mm</button>
              <button class="btn-step" data-step="100">100</button>
              <input type="number" id="jog-step-custom" data-unit="mm" placeholder="mm" style="width: 48px; padding: 2px; font-size: 0.75rem; text-align: center;">
            </div>
            <label class="prop-row" style="cursor:pointer; margin-bottom: 4px;" {tip:hj.holdTip}><span>✋ {T:hj.hold}</span><input type="checkbox" id="jog-hold" style="width:auto;"></label>
            <label class="prop-row not-ruida not-k40" style="cursor:pointer; margin-bottom: 4px;" {tip:hj.keysTip}><span>⌨ {T:hj.keys}</span><input type="checkbox" id="jog-keys" style="width:auto;"></label>
            <div id="jog-hold-note" class="jog-hold-note" style="display: none;">{T:hj.unsupported}</div>
            <div id="jog-pad" style="display: flex; gap: 14px; align-items: center; justify-content: center; margin-bottom: 5px;">
              <div style="width: 140px; display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px;">
                <button class="btn-jog btn-diag lathe-ghost" data-cmd="X-1 Y1">↖</button>
                <button id="jog-y-plus" class="btn-jog lathe-ghost" data-cmd="Y1">Y+</button>
                <button class="btn-jog btn-diag lathe-ghost" data-cmd="X1 Y1">↗</button>
                <button id="jog-x-minus" class="btn-jog" data-cmd="X-1">X−</button>
                <button id="jog-home" class="btn-jog btn-home" {tip:m.jogStopTip}>■</button>
                <button id="jog-x-plus" class="btn-jog" data-cmd="X1">X+</button>
                <button class="btn-jog btn-diag lathe-ghost" data-cmd="X-1 Y-1">↙</button>
                <button id="jog-y-minus" class="btn-jog lathe-ghost" data-cmd="Y-1">Y−</button>
                <button class="btn-jog btn-diag lathe-ghost" data-cmd="X1 Y-1">↘</button>
              </div>
              <div class="not-ruida not-k40" style="width: 1px; height: 110px; background: var(--border-color);"></div>
              <div class="not-ruida not-k40" style="display: flex; flex-direction: column; gap: 8px; width: 50px;">
                <button class="btn-jog btn-z" data-cmd="Z1">Z+</button>
                <button class="btn-jog btn-z" data-cmd="Z-1">Z−</button>
              </div>
            </div>
            <div id="jog-ext" class="not-ruida not-k40" style="display: none;"></div>
            <div class="jog-levels" {tip:hj.levelTip}>
              <button type="button" class="btn-step jog-level" data-level="slow">{T:hj.slow}</button>
              <button type="button" class="btn-step jog-level active" data-level="medium">{T:hj.medium}</button>
              <button type="button" class="btn-step jog-level" data-level="fast">{T:hj.fast}</button>
            </div>
            <div style="display: flex; align-items: center; gap: 8px; padding: 2px 4px;">
              <input type="range" id="jog-feed-slider" min="50" max="5000" step="50" value="1000" style="flex: 1; min-width: 0; accent-color: var(--accent-color);">
              <span id="jog-feed-display" style="font-size: 0.72rem; font-family: var(--font-mono); color: var(--text-muted); width: 80px; text-align: right;">1000 mm/min</span>
            </div>
          </div>
        </div>

        <div class="menu-section-unified">
          <h3 class="menu-trigger">{T:m.statusSection}</h3>
          <div class="menu-body rp-box">
            <div id="machine-mpos" class="tool-scope m-mpos"></div>
            {s:pinLeds}
            <div class="m-btn-grid">
              <button id="m-unlock" class="btn-secondary not-ruida" {tip:m.unlockTip}>🔓 {T:m.unlock}</button>
              <button id="m-home" class="btn-secondary" {tip:m.homeTip}>⌂ {T:m.home}</button>
              <button id="m-reset" class="btn-secondary" {tip:m.resetTip}>⟲ {T:m.reset}</button>
              <button id="m-zero-xy" class="btn-secondary not-lathe not-ruida not-k40" {tip:m.zeroXYTip}>◎ XY=0</button>
              <button id="m-zero-z" class="btn-secondary not-ruida not-k40" {tip:m.zeroZTip}>⊥ Z=0</button>
              <button id="m-goto-zero" class="btn-secondary not-lathe" {tip:m.gotoZeroTip}>➜ 0,0</button>
              <button id="m-zero-home" class="btn-secondary not-lathe not-ruida not-k40 not-marlin" {tip:m.zeroHomeTip}>⌂ {T:m.zeroHome}</button>
            </div>
            {s:wcsRow}
          </div>
        </div>

        {s:latheZero}

        <div class="menu-section-unified not-lathe">
          <h3 class="menu-trigger">{T:rp.positionJob}</h3>
          <div class="menu-body rp-box">
            <button id="btn-job-frame" class="btn-secondary only-laser" {tip:frame.tip}>▢ {T:frame.btn}</button>
            <button id="btn-job-here" class="btn-secondary not-lathe not-ruida not-k40" {tip:jobhere.tip}>{s:iconJobHere} {T:jobhere.title}</button>
            <button id="btn-setup-sheet" class="btn-secondary not-lathe" {tip:sheet.tip}>📋 {T:sheet.btn}</button>
          </div>
        </div>

        </div>
        <div class="rp-sub" data-sub="m-tool">
        {s:spindlePanel}

        {s:probePanel}

        {s:vfdPanel}
        </div>
        <div class="rp-sub" data-sub="m-extra">
        {s:macroPanel}

        {s:workshopPanel}

        <div class="menu-section-unified" id="watch-section">
          <h3 class="menu-trigger">{T:watch.title}</h3>
          <div class="menu-body rp-box">
            <div class="tool-scope">{T:watch.intro}</div>
            <div id="watch-dir" class="watch-dir"></div>
            <div id="watch-list" class="watch-list"></div>
            <div class="m-btn-grid">
              <button id="watch-choose" class="btn-secondary btn-compact">📁 {T:watch.choose}</button>
              <button id="watch-clear" class="btn-secondary btn-compact" style="display: none;">✕ {T:watch.clear}</button>
            </div>
          </div>
        </div>
        </div>
      </div>
    </div>

    <!-- ================= KONSOLE (immer sichtbar) ================= -->
    <div class="rp-console" id="rp-console">
      <div class="rp-console-head" id="rp-console-toggle" {tip:rp.consoleTip}>
        {s:iconConsole} {T:rp.console}<span class="rp-console-last" id="rp-console-last"></span><span class="rp-console-new" id="rp-console-new"></span><span class="rp-console-arrow">▾</span>
      </div>
      <div class="rp-console-body">
        <div id="console-log">
          <p class="system-msg">{t:rp.ready}</p>
        </div>
        <div class="rp-console-input not-cut">
          <input type="text" id="cmd-input" {ph:rp.cmdPh}>
          <button id="send-cmd-btn" class="btn-primary">{T:rp.send}</button>
        </div>
      </div>
    </div>
  "#;

pub fn esc_html(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            _ => o.push(c),
        }
    }
    o
}

pub fn esc_attr(s: &str) -> String {
    esc_html(s).replace('"', "&quot;")
}

/// wie esc_attr, dazu ' (für fremde Namen, wie esc() in src/ui/vfdPanel.ts)
pub fn esc5(s: &str) -> String {
    esc_attr(s).replace('\'', "&#39;")
}

/// Platzhalter einer Vorlage der Reihe nach: (Anfang, Ende, Art, Name)
fn marks(tpl: &'static str) -> impl Iterator<Item = (usize, usize, &'static str, &'static str)> {
    let mut pos = 0;
    std::iter::from_fn(move || {
        let a = pos + tpl[pos..].find('{')?;
        let b = a + tpl[a..].find('}')?;
        pos = b + 1;
        let (kind, name) = tpl[a + 1..b].split_once(':')?;
        Some((a, b + 1, kind, name))
    })
}

/// alle Übersetzungs-Schlüssel einer Vorlage (ohne doppelte, in Reihenfolge)
pub fn keys_of(tpl: &'static str) -> Vec<&'static str> {
    let mut v: Vec<&str> = vec![];
    for (_, _, kind, name) in marks(tpl) {
        if kind != "s" && !v.contains(&name) {
            v.push(name);
        }
    }
    v
}

/// Vorlage füllen. tx: Schlüssel → Text (fehlt einer, steht der Schlüssel da, wie bei t()); s: Teile.
/// Arten: {T:key} <span data-i18n>, {t:key} roh, {h:key}/{a:key}/{e:key} maskiert (esc_html/esc_attr/esc5),
/// {tip:key}/{ph:key} Attribute, {s:name} Teil
pub fn expand(cmd: &str, tpl: &'static str, tx: &Map<String, Value>, s: &Map<String, Value>) -> Result<String, String> {
    let text = |k: &str| tx.get(k).and_then(|v| v.as_str()).unwrap_or(k).to_string();
    let mut o = String::with_capacity(tpl.len() * 3);
    let mut last = 0;
    for (a, b, kind, name) in marks(tpl) {
        o.push_str(&tpl[last..a]);
        last = b;
        match kind {
            "T" => o.push_str(&format!(r#"<span data-i18n="{name}">{}</span>"#, esc_html(&text(name)))),
            "t" => o.push_str(&text(name)),
            "e" => o.push_str(&esc5(&text(name))),
            "h" => o.push_str(&esc_html(&text(name))),
            "a" => o.push_str(&esc_attr(&text(name))),
            "tip" => o.push_str(&format!(r#"data-i18n-tip="{name}" data-tip="{}""#, esc_attr(&text(name)))),
            "ph" => o.push_str(&format!(r#"data-i18n-ph="{name}" placeholder="{}""#, esc_attr(&text(name)))),
            _ => o.push_str(s.get(name).and_then(|v| v.as_str()).ok_or_else(|| format!("{cmd}: s.{name}"))?),
        }
    }
    o.push_str(&tpl[last..]);
    Ok(o)
}

/// alle Übersetzungs-Schlüssel der rechten Seite
pub fn keys() -> Vec<&'static str> {
    keys_of(TPL)
}

/// HTML der rechten Seite bauen
pub fn build(tx: &Map<String, Value>, s: &Map<String, Value>) -> Result<String, String> {
    expand("right_panel", TPL, tx, s)
}

/// Befehl "right_panel": {keys: true} → {keys}; {tx, s} → {html}
pub fn run(a: &Value) -> Result<Value, String> {
    if a.get("keys").and_then(|v| v.as_bool()) == Some(true) {
        return Ok(json!({ "keys": keys() }));
    }
    let empty = Map::new();
    let tx = a.get("tx").and_then(|v| v.as_object()).unwrap_or(&empty);
    let s = a.get("s").and_then(|v| v.as_object()).ok_or("right_panel: s")?;
    Ok(json!({ "html": build(tx, s)? }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jeder Unter-Reiter hat genau eine Seite, jede Seite genau einen Knopf; je Reiter ist am Anfang einer offen
    #[test]
    fn every_sub_tab_has_its_page() {
        // (Name, am Anfang offen) aller Stellen, die so anfangen
        let find = |start: &str| -> Vec<(&str, bool)> {
            TPL.split(start)
                .skip(1)
                .filter(|t| t.starts_with('"') || t.starts_with(" active\""))
                .map(|t| (t.split("data-sub=\"").nth(1).unwrap().split('"').next().unwrap(), t.starts_with(" active")))
                .collect()
        };
        let tabs = find("<button class=\"rp-subtab");
        assert_eq!(tabs, find("<div class=\"rp-sub"));
        assert_eq!(tabs.iter().map(|t| t.0).collect::<Vec<_>>(), ["o-edit", "o-more", "c-output", "c-material", "c-settings", "m-connect", "m-move", "m-tool", "m-extra"]);
        assert_eq!(tabs.iter().filter(|t| t.1).map(|t| t.0).collect::<Vec<_>>(), ["o-edit", "c-output", "m-connect"]);
        // gleich viele <div> wie </div>: keine Seite steckt versehentlich in einer anderen
        assert_eq!(TPL.matches("<div").count(), TPL.matches("</div>").count());
    }

    #[test]
    fn every_mark_is_known_and_stop_is_there() {
        for (_, _, kind, _) in marks(TPL) {
            assert!(matches!(kind, "T" | "t" | "tip" | "ph" | "s"), "{kind}");
        }
        assert!(keys().contains(&"rp.stop"));
        assert!(TPL.contains(r#"<button id="btn-job-stop" class="btn-secondary job-stop""#));
        let mut tx = Map::new();
        tx.insert("rp.stop".into(), json!(r#"Stop <&> "x""#));
        let mut s = Map::new();
        for (_, _, kind, name) in marks(TPL) {
            if kind == "s" {
                s.insert(name.into(), json!(""));
            }
        }
        let h = build(&tx, &s).unwrap();
        assert!(h.contains(r#"<span data-i18n="rp.stop">Stop &lt;&amp;&gt; "x"</span>"#));
        assert!(h.contains(r#"data-i18n-tip="rp.stopTip" data-tip="rp.stopTip""#));
        s.remove("vfdPanel");
        assert!(build(&tx, &s).is_err());
    }
}
