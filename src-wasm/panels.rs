//! KLEINE ABSCHNITTE DER RECHTEN SEITE (Spindel, Antasten, Laser-Ebenen, Plasma, Drehbank, Plotter, Rohteil, Orte …)
//! als HTML – wie PANELS_TS in src/ui/panelTpl.ts bisher (vorher direkt in den einzelnen src/ui/*Panel.ts), Zeichen
//! für Zeichen (tests/panelTplRust.test.ts vergleicht beide).
//!
//! ERZEUGT von scripts/genPanelTpl.mjs aus src/ui/panelTpl.ts – nicht von Hand ändern, sondern dort und neu erzeugen.
//!
//! NUR DAS HTML: alle Knöpfe und Felder binden weiterhin die einzelnen Module über ihre ids. Platzhalter wie in
//! rightpanel.rs, dazu {h:key} (Text wie escapeHtml) und {a:key} (wie escapeAttr).

use crate::rightpanel;
use serde_json::{json, Map, Value};

/// (Name, Vorlage)
const PANELS: &[(&str, &str)] = &[
    ("modeSwitch", r##"
    <div class="machine-switch" role="tablist">
      <button class="ms-btn" data-mode="mill" {tip:mode.millTip}>🛠️ {T:mode.mill}</button>
      <button class="ms-btn" data-mode="laser" {tip:mode.laserTip}>🔦 {T:mode.laser}</button>
      <button class="ms-btn" data-mode="plasma" {tip:mode.plasmaTip}>🔥 {T:mode.plasma}</button>
      <button class="ms-btn" data-mode="lathe" {tip:mode.latheTip}>🔩 {T:mode.lathe}</button>
      <button class="ms-btn" data-mode="plotter" {tip:mode.plotterTip}>✂️ {T:mode.plotter}</button>
    </div>"##),
    ("laserLayers", r##"
    <div class="menu-section-unified only-laser">
      <h3 class="menu-trigger">{T:laser.layers}</h3>
      <div class="menu-body rp-box">
        <div id="laser-layer-list" class="ll-list"></div>
        <button id="laser-layer-new" class="btn-secondary btn-compact" {tip:laser.newTip}>＋ {T:laser.newLayer}</button>
        <div id="laser-layer-scope" class="tool-scope"></div>
      </div>
    </div>"##),
    ("laserSettings", r##"
    <div class="menu-section-unified only-laser">
      <h3 class="menu-trigger">{T:laser.settings}</h3>
      <div class="menu-body rp-box">
        <div class="prop-row" {tip:laser.sMaxTip}>{T:laser.sMax}<input type="number" id="laser-smax" min="1" step="1" class="prop-input"></div>
        <label class="prop-row" style="cursor:pointer;" {tip:laser.dynamicTip}><span>{T:laser.dynamic}</span><input type="checkbox" id="laser-dynamic" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:cam.avoidCutTip}><span>{T:cam.avoidCut}</span><input type="checkbox" id="laser-avoid" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:cam.optOrderTip}><span>{T:cam.optOrder}</span><input type="checkbox" id="laser-order" style="width:auto;"></label>
        <div class="tool-scope">{T:laser.grblHint}</div>
      </div>
    </div>"##),
    ("plasmaCuts", r##"
    <div class="menu-section-unified only-plasma">
      <h3 class="menu-trigger">{T:plasma.cuts}</h3>
      <div class="menu-body rp-box">
        <div id="plasma-cut-list" class="ll-list"></div>
        <button id="plasma-cut-new" class="btn-secondary btn-compact" {tip:plasma.newTip}>＋ {T:plasma.newCut}</button>
        <div id="plasma-cut-scope" class="tool-scope"></div>
        <div class="prop-row" id="plasma-op-row" style="display:none;" {tip:pop.tip}>{T:pop.label}
          <select id="plasma-op" class="prop-input" style="width: 130px;">
            <option value="" disabled hidden data-i18n="pop.mixed">{T:pop.mixed}</option>
            <option value="auto" data-i18n="pop.auto">{T:pop.auto}</option><option value="cut" data-i18n="pop.cut">{T:pop.cut}</option><option value="spot" data-i18n="pop.spot">{T:pop.spot}</option><option value="skip" data-i18n="pop.skip">{T:pop.skip}</option>
          </select>
        </div>
      </div>
    </div>"##),
    ("plasmaSettings", r##"
    <div class="menu-section-unified only-plasma">
      <h3 class="menu-trigger">{T:plasma.settings}</h3>
      <div class="menu-body rp-box">
        <label class="prop-row" style="cursor:pointer;" {tip:plasma.useZTip}><span>{T:plasma.useZ}</span><input type="checkbox" id="plasma-usez" style="width:auto;"></label>
        <div class="prop-row">{T:plasma.safeZ}<input type="number" id="plasma-safez" min="0" step="1" class="prop-input"></div>
        <label class="prop-row" style="cursor:pointer;" {tip:plasma.probeTip}><span>{T:plasma.probe}</span><input type="checkbox" id="plasma-probe" style="width:auto;"></label>
        <div class="prop-row" {tip:plasma.probeOffsetTip}>{T:plasma.probeOffset}<input type="number" id="plasma-probe-offset" step="0.1" class="prop-input"></div>
        <div class="prop-row" {tip:plasma.probeDistTip}>{T:plasma.probeDist}<input type="number" id="plasma-probe-dist" min="5" max="500" step="5" class="prop-input"></div>
        <div class="prop-row" {tip:plasma.probeSkipTip}>{T:plasma.probeSkip}<input type="number" id="plasma-probe-skip" min="0" max="1000" step="10" class="prop-input"></div>
        <div class="prop-row" {tip:plasma.overcutTip}>{T:plasma.overcut}<input type="number" id="plasma-overcut" min="0" step="0.5" class="prop-input"></div>
        <label class="prop-row" style="cursor:pointer;" {tip:cam.avoidCutTip}><span>{T:cam.avoidCut}</span><input type="checkbox" id="plasma-avoid" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:cam.optOrderTip}><span>{T:cam.optOrder}</span><input type="checkbox" id="plasma-order" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:plasma.spreadTip}><span>{T:plasma.spread}</span><input type="checkbox" id="plasma-spread" style="width:auto;"></label>
        <div class="prop-row" {tip:pop.spotMaxTip}>{T:pop.spotMax}<input type="number" id="plasma-spotmax" min="0" max="100" step="1" class="prop-input"></div>
        <div class="prop-row" {tip:pop.spotTimeTip}>{T:pop.spotTime}<input type="number" id="plasma-spottime" min="20" max="2000" step="10" class="prop-input"></div>
        <div class="prop-row" {tip:pierce.tip}>{T:pierce.label}<span style="display:flex;gap:6px;align-items:center;"><b id="pierce-count"></b><button id="pierce-reset" type="button" class="btn-secondary btn-compact">{T:pierce.reset}</button></span></div>
        <div class="prop-row" {tip:pierce.limitTip}>{T:pierce.limit}<input type="number" id="pierce-limit" min="0" step="50" class="prop-input"></div>
        <div class="tool-scope">{T:plasma.hint}</div>
      </div>
    </div>
    <div class="menu-section-unified only-plasma">
      <h3 class="menu-trigger">{T:thc.title}</h3>
      <div class="menu-body rp-box">
        <div class="prop-row" {tip:thc.modeTip}>{T:thc.mode}
          <select id="plasma-thc" class="prop-input" style="width: 130px;">
            <option value="none" data-i18n="thc.none">{T:thc.none}</option>
            <option value="external" data-i18n="thc.external">{T:thc.external}</option>
            <option value="grblhal" data-i18n="thc.grblhal">{T:thc.grblhal}</option>
          </select>
        </div>
        <div class="prop-row thc-ext" {tip:thc.outTip}>{T:thc.out}
          <select id="plasma-thc-out" class="prop-input" style="width: 130px;">
            <option value="M8">M8 (Flood)</option>
            <option value="M7">M7 (Mist)</option>
          </select>
        </div>
        <div class="prop-row thc-hal" {tip:thc.antiDiveTip}>{T:thc.antiDive}<input type="number" id="plasma-antidive" min="0" step="1" class="prop-input"></div>
        <div class="prop-row" {tip:thc.smallHoleTip}>{T:thc.smallHole}<input type="number" id="plasma-smallhole" min="0" step="1" class="prop-input"></div>
        <div class="prop-row" {tip:thc.holeSpeedTip}>{T:thc.holeSpeed}<input type="number" id="plasma-holespeed" min="10" max="100" step="5" class="prop-input"></div>
        <div id="thc-hint" class="tool-scope"></div>
      </div>
    </div>"##),
    ("lathePanel", r##"
    <div class="menu-section-unified only-lathe">
      <h3 class="menu-trigger"><span data-i18n="lathe.title">{a:lathe.title}</span></h3>
      <div class="menu-body rp-box">
        <div class="tool-scope"><span data-i18n="lathe.drawHint">{a:lathe.drawHint}</span></div>
        <button id="lathe-open" class="btn-primary" {tip:lathe.openTip}>🔩 <span data-i18n="lathe.open">{a:lathe.open}</span></button>
        <button id="lathe-take" class="btn-secondary btn-compact" {tip:lathe.takeTip}><span data-i18n="lathe.take">{a:lathe.take}</span></button>
        <div id="lathe-info" class="tool-scope" style="white-space:pre-line;"></div>
      </div>
    </div>"##),
    ("latheZero", r##"
    <div class="menu-section-unified only-lathe">
      <h3 class="menu-trigger"><span data-i18n="lathe.zero">{a:lathe.zero}</span></h3>
      <div class="menu-body rp-box" data-unit-scope="none">
        <div class="tool-scope"><span data-i18n="lathe.zeroHint">{a:lathe.zeroHint}</span></div>
        <div class="prop-row" {tip:lathe.zeroXTip}><span data-i18n="lathe.zeroX">{a:lathe.zeroX}</span><span style="display:flex;gap:4px;"><input type="number" id="lathe-zx" step="0.01" min="0" class="prop-input"><button id="lathe-zx-set" class="btn-secondary btn-compact">X</button></span></div>
        <div class="prop-row" {tip:lathe.zeroZTip}><span data-i18n="lathe.zeroZ">{a:lathe.zeroZ}</span><span style="display:flex;gap:4px;"><input type="number" id="lathe-zz" step="0.01" value="0" class="prop-input"><button id="lathe-zz-set" class="btn-secondary btn-compact">Z</button></span></div>
      </div>
    </div>"##),
    ("plotterPen", r##"
    <div class="menu-section-unified only-plotter needs-sel" id="plt-pen-sec">
      <h3 class="menu-trigger">{T:plt.penTitle}</h3>
      <div class="menu-body rp-box">
        <div class="prop-row" {tip:plt.penTip}>{T:plt.pen}<select id="plt-pen" class="prop-input" style="width: 150px;"><option value="1">1</option><option value="2">2</option><option value="3">3</option><option value="4">4</option><option value="5">5</option><option value="6">6</option><option value="7">7</option><option value="8">8</option></select></div>
      </div>
    </div>"##),
    ("plotterSettings", r##"
    <div class="menu-section-unified only-plotter">
      <h3 class="menu-trigger">✂️ {T:plt.title}</h3>
      <div class="menu-body rp-box">
        <div class="prop-row" {tip:plt.kindTip}>{T:plt.kind}<select id="plt-kind" class="prop-input" style="width: 150px;"><option value="cut">{T:plt.kind.cut}</option><option value="pen">{T:plt.kind.pen}</option></select></div>
        <div class="prop-row" {tip:plt.formatTip}>{T:plt.format}<select id="plt-format" class="prop-input" style="width: 150px;"><option value="hpgl">{T:plt.format.hpgl}</option><option value="gcode">{T:plt.format.gcode}</option></select></div>
        <div class="prop-row" {tip:plt.speedTip}>{T:plt.speed}<input type="number" id="plt-speed" step="1" min="0" max="2000" class="prop-input"></div>
        <div class="plt-cut">
          <div class="prop-row" {tip:plt.knifeOffsetTip}>{T:plt.knifeOffset}<input type="number" id="plt-knife" step="0.05" min="0" max="5" class="prop-input"></div>
          <div class="prop-row" {tip:plt.overcutTip}>{T:plt.overcut}<input type="number" id="plt-overcut" step="0.5" min="0" max="20" class="prop-input"></div>
          <div class="prop-row" {tip:plt.swivelTip}>{T:plt.swivel}<input type="number" id="plt-swivel" step="5" min="0" max="180" class="prop-input" data-unit="none"></div>
          <label class="prop-row" style="cursor:pointer;" {tip:plt.turnTip}><span>{T:plt.turn}</span><input type="checkbox" id="plt-turn" style="width:auto;"></label>
        </div>
        <label class="prop-row" style="cursor:pointer;" {tip:plt.innerFirstTip}><span>{T:plt.innerFirst}</span><input type="checkbox" id="plt-inner" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:cam.optOrderTip}><span>{T:cam.optOrder}</span><input type="checkbox" id="plt-optimize" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:plt.joinTip}><span>{T:plt.join}</span><input type="checkbox" id="plt-join" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:plt.mirrorTip}><span>{T:plt.mirror}</span><input type="checkbox" id="plt-mirror" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:plt.swapTip}><span>{T:plt.swap}</span><input type="checkbox" id="plt-swap" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:plt.originTip}><span>{T:plt.origin}</span><input type="checkbox" id="plt-origin" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:plt.onlySelTip}><span>{T:plt.onlySel}</span><input type="checkbox" id="plt-onlysel" style="width:auto;"></label>
        <div class="plt-gcode">
          <div class="prop-row" {tip:plt.travelTip}>{T:plt.travel}<input type="number" id="plt-travel" step="1" min="0" max="2000" class="prop-input"></div>
          <div class="prop-row" {tip:plt.penModeTip}>{T:plt.penMode}<select id="plt-penmode" class="prop-input" style="width: 150px;"><option value="z">{T:plt.penMode.z}</option><option value="cmd">{T:plt.penMode.cmd}</option></select></div>
          <div class="plt-z">
            <div class="prop-row" {tip:plt.zUpTip}>{T:plt.zUp}<input type="number" id="plt-zup" step="0.5" min="-200" max="200" class="prop-input"></div>
            <div class="prop-row" {tip:plt.zDownTip}>{T:plt.zDown}<input type="number" id="plt-zdown" step="0.1" min="-200" max="200" class="prop-input"></div>
            <div class="prop-row">{T:plt.zFeed}<input type="number" id="plt-zfeed" step="50" min="1" max="20000" class="prop-input"></div>
          </div>
          <div class="plt-cmd">
            <div class="prop-row" {tip:plt.cmdTip}>{T:plt.upCmd}<textarea id="plt-upcmd" rows="1" class="prop-input" spellcheck="false" style="font-family:monospace;resize:vertical;"></textarea></div>
            <div class="prop-row" {tip:plt.cmdTip}>{T:plt.downCmd}<textarea id="plt-downcmd" rows="1" class="prop-input" spellcheck="false" style="font-family:monospace;resize:vertical;"></textarea></div>
            <div class="tool-scope" style="color:var(--color-warning);">{T:plt.cmdWarn}</div>
          </div>
          <div class="prop-row" {tip:plt.dwellTip}>{T:plt.dwell}<input type="number" id="plt-dwell" step="0.05" min="0" max="10" class="prop-input" data-unit="none"></div>
        </div>
        <div style="display:flex;gap:6px;margin-top:6px;">
          <button id="plt-preview" type="button" class="btn-secondary" style="flex:1;" {tip:plt.previewTip}>👁 {T:plt.preview}</button>
          <button id="plt-save" type="button" class="btn-secondary" style="flex:1;" {tip:plt.saveTip}>💾 {T:plt.save}</button>
        </div>
        <div id="plt-result" class="tool-scope" style="white-space:pre-line;"></div>
        <div class="plt-send" style="border-top:1px solid var(--border-color);margin-top:8px;padding-top:6px;">
          <div class="prop-row" {tip:plt.send.portTip}>{T:plt.send.port}<span style="display:flex;gap:4px;align-items:center;"><select id="plt-port" class="prop-input" style="width: 150px;"></select><button id="plt-ports" type="button" class="btn-secondary btn-compact" {tip:plt.send.refreshTip}>🔄</button></span></div>
          <div class="prop-row" {tip:plt.send.baudTip}>{T:plt.send.baud}<select id="plt-baud" class="prop-input" style="width: 150px;"><option value="9600">9600</option><option value="19200">19200</option><option value="38400">38400</option><option value="57600">57600</option><option value="115200">115200</option></select></div>
          <div class="prop-row" {tip:plt.send.flowTip}>{T:plt.send.flow}<select id="plt-flow" class="prop-input" style="width: 150px;"><option value="software">{T:plt.send.flow.software}</option><option value="hardware">{T:plt.send.flow.hardware}</option><option value="none">{T:plt.send.flow.none}</option></select></div>
          <div style="display:flex;gap:6px;margin-top:6px;">
            <button id="plt-send" type="button" class="btn-primary" style="flex:1;" {tip:plt.send.tip}>▶ {T:plt.send.button}</button>
            <button id="plt-send-stop" type="button" class="btn-secondary job-stop" {tip:plt.send.stopTip}>⏹ {T:rp.stop}</button>
          </div>
          <div id="plt-send-status" class="tool-scope"></div>
          <div class="tool-scope">{T:plt.send.note}</div>
        </div>
        <div class="tool-scope">{T:plt.untested}</div>
      </div>
    </div>"##),
    ("toolPicker", r##"
    <div class="menu-section-unified only-mill">
      <h3 class="menu-trigger">{T:tool.section}</h3>
      <div class="menu-body rp-box tool-picker">
        <div class="tool-pick-row">
          <span id="cam-tool-swatch" class="tool-dot tool-dot-lg"></span>
          <select id="cam-tool-select" class="prop-input" {tip:tool.selectTip}></select>
          <button id="cam-tool-edit" class="btn-secondary btn-icon" {tip:tool.editTip}>✎</button>
          <button id="cam-tool-new" class="btn-secondary btn-icon" {tip:tool.newTip}>＋</button>
        </div>
        <div id="cam-tool-info" class="tool-info"></div>
        <label class="prop-row needs-sel" {tip:tool.restTip}>{T:tool.rest}
          <select id="cam-rest-select" class="prop-input" style="width: 140px;"></select></label>
        <div id="cam-tool-scope" class="tool-scope"></div>
        <button id="cam-assign-tools" class="btn-secondary" style="width:100%;margin-top:6px;" {tip:ops.assignTip}>🔧 {T:ops.assignTitle}</button>
      </div>
    </div>"##),
    ("toolSummary", r##"
    <div class="menu-section-unified only-mill">
      <h3 class="menu-trigger">{T:tool.jobTools}</h3>
      <div class="menu-body">
        <div id="cam-tool-summary" class="tool-summary"></div>
      </div>
    </div>"##),
    ("opsPanel", r##"
    <div class="menu-section-unified only-mill needs-sel">
      <h3 class="menu-trigger">{T:ops.title}</h3>
      <div class="menu-body rp-box">
        <label class="prop-row" id="ops-for-row" style="display:none;" {tip:ops.forTip}>{T:ops.for}
          <select id="ops-for" class="prop-input" style="width:170px;"></select></label>
        <div id="ops-list"></div>
        <button id="ops-add" class="btn-secondary" style="width:100%;margin-top:4px;" {tip:ops.addTip}>＋ {T:ops.add}</button>
        <div id="ops-scope" class="tool-scope"></div>
      </div>
    </div>"##),
    ("millProfilePicker", r##"
    <div class="needs-sel" {tip:mprof.tip}>
      <div class="tool-pick-row">
        <select id="mprof-select" class="prop-input" aria-label="{e:mprof.label}"></select>
        <button id="mprof-manage" class="btn-secondary btn-icon" {tip:mprof.manageTip}>📚</button>
      </div>
      <div id="mprof-status" class="tool-scope"></div>
    </div>"##),
    ("postRows", r##"
    <div class="only-mill rp-box" id="post-box" data-unit-scope="none">
      <div class="prop-row" {tip:post.tip}>{T:post.label}
        <select id="post-id" class="prop-input" style="width: 150px;"><option value="grbl">GRBL</option><option value="linuxcnc">LinuxCNC</option><option value="mach3">Mach3</option><option value="mach4">Mach4</option></select>
      </div>
      <div class="prop-row" {tip:post.unitTip}>{T:post.unit}
        <select id="post-unit" class="prop-input" style="width: 150px;">
          <option value="mm" data-i18n="post.unitMm">mm (G21)</option>
          <option value="inch" data-i18n="post.unitInch">inch (G20)</option>
        </select>
      </div>
      <div class="prop-row" id="post-tools-row" {tip:post.toolsTip}>{T:post.tools}
        <select id="post-tools" class="prop-input" style="width: 150px;">
          <option value="table" data-i18n="post.toolsTable">Tool table</option>
          <option value="pause" data-i18n="post.toolsPause">Pause</option>
        </select>
      </div>
      <div id="post-note" class="tool-info"></div>
    </div>"##),
    ("stockSection", r##"
    <div class="menu-section-unified not-lathe not-cut">
      <h3 class="menu-trigger">{T:stock.title}</h3>
      <div class="menu-body rp-box">
        <div id="stock-status" class="tool-info"></div>
        <label class="prop-row" style="cursor:pointer;"><span>{T:stock.show}</span><input type="checkbox" id="stock-show" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:stock.skipUsedTip}><span>{T:stock.skipUsed}</span><input type="checkbox" id="stock-skip-used" style="width:auto;"></label>
        <div class="prop-row">{T:stock.w}<input type="number" id="stock-w" min="1" step="10" class="prop-input"></div>
        <div class="prop-row">{T:stock.h}<input type="number" id="stock-h" min="1" step="10" class="prop-input"></div>
        <div class="prop-row" {tip:stock.thickTip}>{T:stock.thick}<input type="number" id="stock-thick" min="0" max="1000" step="0.5" class="prop-input"></div>
        <div class="prop-row" {tip:stock.posTip}>{T:stock.x}<input type="number" id="stock-x" step="1" class="prop-input"></div>
        <div class="prop-row" {tip:stock.posTip}>{T:stock.y}<input type="number" id="stock-y" step="1" class="prop-input"></div>
        <div class="rp-grid2">
          <button id="stock-fit" class="btn-secondary btn-compact" {tip:stock.fitTip}>{T:stock.fit}</button>
          <button id="stock-reset" class="btn-secondary btn-compact" {tip:stock.resetTip}>{T:stock.reset}</button>
        </div>
        <button id="stock-through" class="btn-secondary btn-compact only-mill" {tip:stock.throughTip}>{T:stock.through}</button>
        <div class="prop-row" {tip:stock.marginTip}>{T:stock.margin}<input type="number" id="stock-margin" min="0" step="0.5" class="prop-input"></div>
        <button id="stock-mark" class="btn-secondary btn-compact" {tip:stock.markTip}>✔ {T:stock.mark}</button>
        <div class="rp-grid2">
          <button id="stock-undo" class="btn-secondary btn-compact" {tip:stock.undoTip}>↶ {T:stock.undo}</button>
          <button id="stock-new" class="btn-secondary btn-compact" {tip:stock.newTip}>🆕 {T:stock.new}</button>
        </div>
        <div class="tool-scope">{T:stock.hint}</div>
        <div class="prop-row" {tip:rem.tip}><span>{T:rem.title}</span>
          <select id="rem-list" class="prop-input" style="width: 150px;"></select></div>
        <div class="rp-grid2">
          <button id="rem-load" class="btn-secondary btn-compact" {tip:rem.loadTip}>{T:rem.load}</button>
          <button id="rem-delete" class="btn-secondary btn-compact">{T:rem.delete}</button>
        </div>
        <div class="prop-row"><input type="text" id="rem-name" class="prop-input" maxlength="60" style="flex:1;min-width:0;width:auto;" {ph:rem.namePh}>
          <button id="rem-save" class="btn-secondary btn-compact" style="flex:none;width:auto;" {tip:rem.saveTip}>{T:rem.save}</button></div>
      </div>
    </div>"##),
    ("placesSection", r##"
    <div class="menu-section-unified not-lathe not-ruida not-k40 not-marlin not-cut">
      <h3 class="menu-trigger">{T:place.title}</h3>
      <div class="menu-body rp-box">
        <div class="tool-scope">{T:place.hint}</div>
        <select id="place-list" class="prop-input" style="width:100%;"></select>
        <div id="place-info" class="tool-info" style="line-height:1.45;"></div>
        <button id="place-zero" class="btn-primary btn-compact" {tip:place.zeroTip}>🎯 {T:place.zero}</button>
        <div class="rp-grid2">
          <button id="place-new" class="btn-secondary btn-compact">➕ {T:place.new}</button>
          <button id="place-edit" class="btn-secondary btn-compact">{T:place.edit}</button>
          <button id="place-jaws" class="btn-secondary btn-compact only-mill" {tip:place.jawsTip}>{T:place.jaws}</button>
          <button id="place-del" class="btn-secondary btn-compact">{T:rem.delete}</button>
        </div>
      </div>
    </div>"##),
    ("twoSidedSection", r##"
    <div class="menu-section-unified only-mill">
      <h3 class="menu-trigger">{T:two.title}</h3>
      <div class="menu-body rp-box">
        <div id="two-status" class="tool-info"></div>
        <button id="two-setup" class="btn-secondary btn-compact" {tip:two.setupTip}>⇄ {T:two.setup}</button>
        <div id="two-tools" style="display:none;flex-direction:column;gap:6px;">
          <div class="rp-grid2">
            <button id="two-show-front" class="btn-secondary btn-compact" {tip:two.sideTip}>{T:two.front}</button>
            <button id="two-show-back" class="btn-secondary btn-compact" {tip:two.sideTip}>{T:two.back}</button>
          </div>
          <button id="two-copy" class="btn-secondary btn-compact" {tip:two.copyTip}>⧉ {T:two.copy}</button>
          <button id="two-move" class="btn-secondary btn-compact" {tip:two.moveTip}>➜ {T:two.move}</button>
          <button id="two-through" class="btn-secondary btn-compact" {tip:two.throughTip}>⤓ {T:two.through}</button>
          <button id="two-check" class="btn-secondary btn-compact" {tip:two.checkTip}>✔ {T:two.check}</button>
        </div>
        <div class="tool-scope">{T:two.hint}</div>
      </div>
    </div>"##),
    ("rotarySection", r##"
    <div class="menu-section-unified not-plasma not-lathe not-plotter">
      <h3 class="menu-trigger">⟳ {T:rot.title}</h3>
      <div class="menu-body rp-box">
        <label class="prop-row" style="cursor:pointer;" {tip:rot.onTip}><span>{T:rot.on}</span><input type="checkbox" id="rot-on" style="width:auto;"></label>
        <div id="rot-body">
          <label class="prop-row" {tip:rot.alongTip}>{T:rot.along}
            <select id="rot-along" class="prop-input" style="width:auto;"><option value="x">{T:rot.along.x}</option><option value="y">{T:rot.along.y}</option></select></label>
          <label class="prop-row" {tip:rot.axisTip}>{T:rot.axis}
            <select id="rot-axis" class="prop-input" style="width:auto;"><option value="y" id="rot-axis-port">{T:rot.axis.y}</option><option value="a">{T:rot.axis.a}</option></select></label>
          <label class="prop-row only-laser">{T:rot.kind}
            <select id="rot-kind" class="prop-input" style="width:auto;"><option value="roller">{T:rot.kind.roller}</option><option value="chuck">{T:rot.kind.chuck}</option></select></label>
          <label class="prop-row" {tip:rot.shapeTip}>{T:rot.shape}
            <select id="rot-shape" class="prop-input" style="width:auto;">
              <option value="round">{T:rot.shape.round}</option><option value="rect">{T:rot.shape.rect}</option><option value="poly">{T:rot.shape.poly}</option><option value="cone">{T:rot.shape.cone}</option></select></label>
          <div class="prop-row rot-only-round" {tip:rot.diaTip}>{T:rot.dia}<input type="number" id="rot-dia" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-rect">{T:rot.width}<input type="number" id="rot-w" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-rect">{T:rot.height}<input type="number" id="rot-h" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-poly">{T:rot.sides}<input type="number" id="rot-sides" min="3" max="12" step="1" class="prop-input"></div>
          <div class="prop-row rot-only-poly" {tip:rot.flatsTip}>{T:rot.flats}<input type="number" id="rot-flats" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-cone">{T:rot.d0}<input type="number" id="rot-d0" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-cone">{T:rot.d1}<input type="number" id="rot-d1" min="1" step="0.5" class="prop-input"></div>
          <div class="prop-row rot-only-cone">{T:rot.coneLen}<input type="number" id="rot-len" min="1" step="1" class="prop-input"></div>
          <div class="prop-row only-laser" id="rot-roller-row" {tip:rot.rollerTip}>{T:rot.roller}<input type="number" id="rot-roller" min="1" step="0.1" class="prop-input"></div>
          <div class="prop-row" id="rot-mpr-row" {tip:rot.mprTip}><span id="rot-mpr-label">{T:rot.mpr}</span><input type="number" id="rot-mpr" min="0.1" step="0.1" class="prop-input"></div>
          <label class="prop-row" style="cursor:pointer;" {tip:rot.reverseTip}><span>{T:rot.reverse}</span><input type="checkbox" id="rot-reverse" style="width:auto;"></label>
          <div class="tool-info" id="rot-info"></div>
          <div class="rot-check" id="rot-check"></div>
          <button id="rot-preview" class="btn-secondary btn-compact">🧊 {T:rot.preview}</button>
          <div class="tool-scope only-laser" id="rot-hint">{T:rot.hint}</div>
          <div class="tool-scope only-mill" id="rot-millhint">{T:rot.millHint}</div>
          <div class="tool-scope" id="rot-shapehint"></div>
        </div>
      </div>
    </div>"##),
    ("pinLeds", r##"
    <div class="pin-leds not-ruida not-k40" id="pin-leds">
      <div class="pin-row" id="pin-row-main"></div>
      <div class="pin-row pin-row-ctrl" id="pin-row-ctrl"></div>
      <div class="pin-warn" id="pin-warn" style="display:none;"></div>
      <button id="pin-m119" class="btn-secondary btn-compact only-marlin" {tip:pin.m119Tip}>🔍 {T:pin.m119}</button>
      <div class="pin-test-warn" id="pin-test-warn" style="display:none;"></div>
      <button id="pin-test" class="btn-secondary btn-compact not-marlin" {tip:pin.testTip}>🧪 {T:pin.test}</button>
    </div>"##),
    ("wcsRow", r##"
    <div class="m-wcs not-ruida not-k40 not-marlin" {tip:wcs.tip}>
      <label for="m-wcs-sel">{T:wcs.label}</label>
      <select id="m-wcs-sel" disabled>
        <option value="">—</option>
        <option value="G54">G54</option><option value="G55">G55</option><option value="G56">G56</option><option value="G57">G57</option><option value="G58">G58</option><option value="G59">G59</option>
      </select>
      <button id="m-wcs-zero" class="btn-secondary" disabled {tip:wcs.zeroTip}>{T:wcs.zero}</button>
    </div>"##),
    ("macroPanel", r##"
    <div class="menu-section-unified not-ruida not-k40" id="macro-section">
      <h3 class="menu-trigger">{T:macro.section}</h3>
      <div class="menu-body rp-box">
        <div id="macro-buttons" class="m-btn-grid"></div>
        <div id="macro-empty" class="dlg-hint">{T:macro.empty}</div>
        <button id="macro-edit" class="btn-secondary btn-compact" {tip:macro.editTip}>✎ {T:macro.edit}</button>
      </div>
    </div>"##),
    ("spindlePanel", r##"
    <div class="menu-section-unified not-ruida not-k40" id="spindle-section">
      <h3 class="menu-trigger"><span class="mill-lathe">{T:sp.titleMill}</span><span class="only-laser">{T:sp.titleLaser}</span><span class="only-plasma">{T:sp.titlePlasma}</span></h3>
      <div class="menu-body rp-box">
        <datalist id="ov-ticks"><option value="50"></option><option value="100"></option><option value="150"></option></datalist>

        <!-- ===== Fräse: Spindel ===== -->
        <div class="mill-lathe sp-block">
          <div class="sp-state-row"><span id="sp-state" class="sp-state sp-off">{T:sp.off}</span><span id="sp-max" class="sp-max"></span></div>
          <div class="prop-row" {tip:sp.rpmTip}>{T:sp.rpm}<input type="number" id="sp-rpm" min="0" step="100" class="prop-input"></div>
          <div class="rp-grid2 sp-dir">
            <label {tip:sp.cwTip}><input type="radio" name="sp-dir" value="M3" checked> ↻ {T:sp.cw}</label>
            <label {tip:sp.ccwTip}><input type="radio" name="sp-dir" value="M4"> ↺ {T:sp.ccw}</label>
          </div>
          <label class="prop-row sp-invert" style="cursor:pointer;" {tip:sp.invertTip}><span>{T:sp.invert}</span><input type="checkbox" id="sp-invert" style="width:auto;"></label>
          <div class="sp-btns">
            <button id="sp-on" class="btn-primary" {tip:sp.onTip}>▶ {T:sp.on}</button>
            <button id="sp-off" class="btn-secondary sp-stop" {tip:sp.offTip}>■ {T:sp.offBtn}</button>
          </div>
        </div>

        <!-- ===== Laser: Testschuss ===== -->
        <div class="only-laser sp-block">
          <div class="prop-row" {tip:lf.powerTip}>{T:lf.power}<input type="number" id="lf-power" min="0.1" max="100" step="0.5" class="prop-input"></div>
          <div class="prop-row" {tip:lf.maxTip}>{T:lf.max}<input type="number" id="lf-max" min="1" max="30" step="1" class="prop-input"></div>
          <button id="lf-fire" class="btn-secondary sp-fire" {tip:lf.fireTip}>🔴 {T:lf.fire}</button>
          <div class="tool-scope">{T:lf.safety}</div>
        </div>

        <!-- ===== Plasma: THC + Brenner-Test ===== -->
        <div class="only-plasma sp-block">
          <div class="sp-state-row"><span id="thc-state" class="sp-state sp-off"></span></div>
          <div class="sp-btns">
            <button id="thc-on" class="btn-secondary" {tip:thc.onTip}>{T:thc.on}</button>
            <button id="thc-off" class="btn-secondary" {tip:thc.offTip}>{T:thc.off}</button>
          </div>
          <div class="sp-pilot">
            <div class="prop-row" {tip:pl.pilotTimeTip}>{T:pl.pilotTime}<input type="number" id="pl-pilot-time" min="0.2" max="2" step="0.1" class="prop-input"></div>
            <button id="pl-pilot" class="btn-secondary sp-fire" {tip:pl.pilotTip}>✨ {T:pl.pilot}</button>
          </div>
          <button id="pl-fire" class="btn-secondary sp-fire" {tip:pl.fireTip}>⚡ {T:pl.fire}</button>
          <div id="thc-manual-hint" class="tool-scope"></div>
        </div>

        <!-- ===== Overrides ===== -->
        <div class="sp-ov-title">{T:m.overrides}</div>
        <div class="m-ov-row"><span>{T:m.ovFeed}</span>
          <button class="btn-secondary btn-icon" data-rt="feedMinus10">−</button>
          <button class="btn-secondary m-ov-val" data-rt="feed100" id="ov-feed-val" {tip:m.ovResetTip}>100%</button>
          <button class="btn-secondary btn-icon" data-rt="feedPlus10">+</button></div>
        <input type="range" id="ov-feed-slider" class="ov-slider" min="{s:ovMin}" max="{s:ovMax}" step="1" value="100" list="ov-ticks">
        <div class="not-plasma not-marlin">
          <div class="m-ov-row"><span><span class="mill-lathe">{T:sp.ovSpindle}</span><span class="only-laser">{T:sp.ovPower}</span></span>
            <button class="btn-secondary btn-icon" data-rt="spindleMinus10">−</button>
            <button class="btn-secondary m-ov-val" data-rt="spindle100" id="ov-spindle-val" {tip:m.ovResetTip}>100%</button>
            <button class="btn-secondary btn-icon" data-rt="spindlePlus10">+</button></div>
          <input type="range" id="ov-spindle-slider" class="ov-slider" min="{s:ovMin}" max="{s:ovMax}" step="1" value="100" list="ov-ticks">
        </div>
        <div class="m-ov-row not-marlin"><span>{T:m.ovRapid}</span>
          <button class="btn-secondary m-ov-small" data-rt="rapid25">25%</button>
          <button class="btn-secondary m-ov-small" data-rt="rapid50">50%</button>
          <button class="btn-secondary m-ov-small" data-rt="rapid100" id="ov-rapid-val">100%</button></div>
        <div class="tool-scope">{T:sp.ovHint}</div>
      </div>
    </div>"##),
    ("probePanel", r##"
    <div class="menu-section-unified only-mill not-ruida not-k40 not-marlin" id="probe-section">
      <h3 class="menu-trigger">{T:pr.title}</h3>
      <div class="menu-body rp-box">
        <div class="pr-sub">{T:pr.plateTitle}</div>
        <div class="pr-live" id="pr-live" {tip:pr.liveTip}></div>
        <div class="prop-row" {tip:pr.plateTip}>{T:pr.plate}<input type="number" id="pr-plate" step="0.01" min="0"  class="prop-input"></div>
        <button id="pr-plate-go" class="btn-secondary" {tip:pr.plateGoTip}>⊥ {T:pr.plateGo}</button>

        {s:xyProbe}

        <div class="pr-sub">{T:pr.sensorTitle}</div>
        <div class="rp-grid2">
          <div class="prop-row" {tip:pr.sxTip}>{T:pr.sx}<input type="number" id="pr-sx" step="0.1"  data-unit="mm" class="prop-input"></div>
          <div class="prop-row" {tip:pr.syTip}>{T:pr.sy}<input type="number" id="pr-sy" step="0.1"  data-unit="mm" class="prop-input"></div>
        </div>
        <button id="pr-here" class="btn-secondary btn-compact" {tip:pr.hereTip}>📍 {T:pr.here}</button>
        <div class="prop-row" {tip:pr.sensorHTip}>{T:pr.sensorH}<input type="number" id="pr-sensorh" step="0.01"   class="prop-input"></div>
        <div class="prop-row" {tip:pr.materialTip}>{T:pr.material}<input type="number" id="pr-material" step="0.1" min="0"  class="prop-input"></div>
        <div id="pr-result" class="tool-scope"></div>
        <button id="pr-sensor-go" class="btn-secondary" {tip:pr.sensorGoTip}>📏 {T:pr.sensorGo}</button>

        <div class="pr-sub">{T:hm.title}</div>
        <div class="rp-grid2">
          <div class="prop-row" {tip:hm.mxTip}>{T:hm.mx}<input type="number" id="pr-mx" step="1" min="1" data-unit="mm" class="prop-input"></div>
          <div class="prop-row" {tip:hm.myTip}>{T:hm.my}<input type="number" id="pr-my" step="1" min="1" data-unit="mm" class="prop-input"></div>
          <div class="prop-row" {tip:hm.mnxTip}>{T:hm.mnx}<input type="number" id="pr-mnx" step="1" min="2"  class="prop-input"></div>
          <div class="prop-row" {tip:hm.mnyTip}>{T:hm.mny}<input type="number" id="pr-mny" step="1" min="2"  class="prop-input"></div>
        </div>
        <div class="prop-row" {tip:hm.hopTip}>{T:hm.hop}<input type="number" id="pr-hop" step="0.5" min="1" data-unit="mm" class="prop-input"></div>
        <label class="prop-row" style="cursor:pointer;" {tip:hm.mzeroTip}>{T:hm.mzero}<input type="checkbox" id="pr-mzero" style="width:auto;"></label>
        <button id="pr-map-go" class="btn-secondary" {tip:hm.goTip}>🗺 {T:hm.go}</button>
        <canvas id="pr-map-view" width="220" height="70" style="width:100%;height:70px;display:none;border-radius:4px;margin-top:4px;"></canvas>
        <div id="pr-map-info" class="tool-scope"></div>
        <label class="prop-row" style="cursor:pointer;" {tip:hm.useTip}>{T:hm.use}<input type="checkbox" id="pr-map-use" style="width:auto;"></label>
        <button id="pr-map-clear" class="btn-secondary btn-compact">🗑 {T:hm.clear}</button>

        <details class="pr-more"><summary>{T:pr.more}</summary>
          <div class="prop-row" {tip:pr.travelTip}>{T:pr.travel}<input type="number" id="pr-travel" step="1" min="1"  class="prop-input"></div>
          <div class="prop-row" {tip:pr.fastTip}>{T:pr.fast}<input type="number" id="pr-fast" step="10" min="10"  class="prop-input"></div>
          <div class="prop-row" {tip:pr.slowTip}>{T:pr.slow}<input type="number" id="pr-slow" step="1" min="1"  class="prop-input"></div>
          <div class="prop-row" {tip:pr.liftTip}>{T:pr.lift}<input type="number" id="pr-lift" step="1" min="0"  class="prop-input"></div>
        </details>
        {s:tcSettings}
        <div class="tool-scope">{T:pr.hint}</div>
      </div>
    </div>"##),
    ("xyProbe", r##"
    <div class="pr-sub">{T:xyp.title}</div>
    <div class="xyp-kinds" role="group"><button type="button" class="btn-secondary btn-compact xyp-kind" data-kind="outer" {tip:xyp.kind.outerTip}>◳ {T:xyp.kind.outer}</button><button type="button" class="btn-secondary btn-compact xyp-kind" data-kind="inner" {tip:xyp.kind.innerTip}>◱ {T:xyp.kind.inner}</button><button type="button" class="btn-secondary btn-compact xyp-kind" data-kind="edge" {tip:xyp.kind.edgeTip}>┃ {T:xyp.kind.edge}</button><button type="button" class="btn-secondary btn-compact xyp-kind" data-kind="hole" {tip:xyp.kind.holeTip}>◎ {T:xyp.kind.hole}</button><button type="button" class="btn-secondary btn-compact xyp-kind" data-kind="part" {tip:xyp.kind.partTip}>▣ {T:xyp.kind.part}</button></div>
    <div id="xyp-draw" class="xyp-draw"></div>
    <div class="tool-scope" id="xyp-hint"></div>
    <div class="prop-row" id="xyp-tip-row" {tip:xyp.tipTip}>{T:xyp.tip}<input type="number" id="xyp-tip" data-unit="mm" step="0.01" min="0" class="prop-input"></div>
    <div class="prop-row" id="xyp-side-row" {tip:xyp.sideTip}>{T:xyp.side}<input type="number" id="xyp-side" data-unit="mm" step="0.01" min="0" class="prop-input"></div>
    <div class="prop-row" id="xyp-search-row" {tip:xyp.searchTip}>{T:xyp.search}<input type="number" id="xyp-search" data-unit="mm" step="1" min="2" class="prop-input"></div>
    <div class="prop-row" id="xyp-along-row" {tip:xyp.alongTip}>{T:xyp.along}<input type="number" id="xyp-along" data-unit="mm" step="1" min="3" class="prop-input"></div>
    <div class="rp-grid2"><div class="prop-row" id="xyp-vx-row" {tip:xyp.vxTip}>{T:xyp.vx}<input type="number" id="xyp-vx" data-unit="mm" step="1"  class="prop-input"></div><div class="prop-row" id="xyp-vy-row" {tip:xyp.vyTip}>{T:xyp.vy}<input type="number" id="xyp-vy" data-unit="mm" step="1"  class="prop-input"></div></div>
    <button id="xyp-go" class="btn-secondary" {tip:xyp.goTip}>⊕ {T:xyp.go}</button>
    <div id="xyp-result" class="tool-scope"></div>
    <button id="xyp-reset" class="btn-secondary btn-compact" style="display:none;">↺ {T:xyp.reset}</button>"##),
    ("tcSettings", r##"
        <div class="pr-sub">{T:tc.title}</div>
        <div class="prop-row" {tip:tc.modeTip}>{T:tc.mode}<select id="tc-mode" class="prop-input" style="width:auto;">
          <option value="0">{T:tc.mode0}</option><option value="1">{T:tc.mode1}</option><option value="2">{T:tc.mode2}</option></select></div>
        <div class="prop-row" {tip:tc.liftTip}>{T:tc.lift}<select id="tc-lift" class="prop-input" style="width:auto;">
          <option value="3">{T:tc.lift3}</option><option value="1">{T:tc.lift1}</option><option value="0">{T:tc.lift0}</option><option value="2">{T:tc.lift2}</option></select></div>
        <div id="tc-workz-row"><div class="prop-row" {tip:tc.workZTip}>{T:tc.workZ}<input type="number" id="tc-workz" step="1" min="0"  class="prop-input"></div></div>
        <div id="tc-safe-row"><div class="prop-row" {tip:tc.safeTip}>{T:tc.safe}<input type="number" id="tc-safe" step="0.5"  data-unit="mm" class="prop-input"></div></div>
        <div class="prop-row" {tip:tc.feedTip}>{T:tc.feed}<input type="number" id="tc-feed" step="100" min="100"  class="prop-input"></div>
        <div id="tc-auto">
          <div class="prop-row" {tip:tc.travelTip}>{T:tc.travel}<input type="number" id="tc-travel" step="1" min="1"  class="prop-input"></div>
          <div id="tc-sensor-only"><div class="prop-row" {tip:tc.szTip}>{T:tc.sz}<input type="number" id="tc-sz" step="0.5"  data-unit="mm" class="prop-input"></div></div>
          <div class="prop-row" {tip:tc.posTip}>{T:tc.pos}<select id="tc-pos" class="prop-input" style="width:auto;">
            <option value="0">{T:tc.pos0}</option><option value="1">{T:tc.pos1}</option></select></div>
          <div id="tc-pos-box">
            <div class="rp-grid2"><div class="prop-row" {tip:tc.xTip}>{T:tc.x}<input type="number" id="tc-x" step="0.1"  data-unit="mm" class="prop-input"></div><div class="prop-row" {tip:tc.yTip}>{T:tc.y}<input type="number" id="tc-y" step="0.1"  data-unit="mm" class="prop-input"></div></div>
            <button id="tc-here" class="btn-secondary btn-compact" {tip:tc.hereTip}>📍 {T:tc.here}</button>
          </div>
          <div class="tool-scope" id="tc-reuse"></div>
          <div id="tc-ref-box">
            <div class="tool-scope" id="tc-ref"></div>
            <button id="tc-ref-go" class="btn-secondary btn-compact" {tip:tc.refGoTip}>📏 {T:tc.refGo}</button>
          </div>
        </div>
        <button id="tc-mag" class="btn-secondary btn-compact only-mill" {tip:mag.tip}>🔧 {T:mag.openDlg}</button>
        <label class="prop-row" style="cursor:pointer;" {tip:tc.m6Tip}>{T:tc.m6}<input type="checkbox" id="tc-m6" style="width:auto;"></label>
        <label class="prop-row" style="cursor:pointer;" {tip:dr.onTip}>{T:dr.on}<input type="checkbox" id="dr-on" style="width:auto;"></label>
        <div id="dr-box">
          <div class="prop-row" {tip:dr.minTip}>{T:dr.min}<input type="number" id="dr-min" step="5" min="5"  class="prop-input"></div>
          <div class="tool-scope" id="dr-how"></div>
        </div>"##),
    ("workshopPanel", r##"
    <div class="menu-section-unified" id="ws-section">
      <h3 class="menu-trigger">{T:ws.title}</h3>
      <div class="menu-body rp-box">
        <div class="tool-scope">{T:ws.intro}</div>
        <div id="ws-list" class="ws-list"></div>
        <div class="ws-add">
          <select id="ws-preset" {tip:ws.presetTip}><option value="shelly1" data-i18n="ws.preset.shelly1">{e:ws.preset.shelly1}</option><option value="shelly2" data-i18n="ws.preset.shelly2">{e:ws.preset.shelly2}</option><option value="tasmota" data-i18n="ws.preset.tasmota">{e:ws.preset.tasmota}</option><option value="tasmotaMqtt" data-i18n="ws.preset.tasmotaMqtt">{e:ws.preset.tasmotaMqtt}</option><option value="haWebhook" data-i18n="ws.preset.haWebhook">{e:ws.preset.haWebhook}</option><option value="http" data-i18n="ws.preset.http">{e:ws.preset.http}</option><option value="mqtt" data-i18n="ws.preset.mqtt">{e:ws.preset.mqtt}</option></select>
          <button id="ws-add" class="btn-secondary btn-compact">＋ {T:ws.add}</button>
        </div>
      </div>
    </div>"##),
];

fn tpl(name: &str) -> Option<&'static str> {
    PANELS.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}

/// Befehl "ui_panel": {name, keys: true} → {keys}; {name, tx, s} → {html}
pub fn run(a: &Value) -> Result<Value, String> {
    let name = a.get("name").and_then(|v| v.as_str()).ok_or("ui_panel: name")?;
    let tpl = tpl(name).ok_or("ui_panel: unbekannter Abschnitt")?;
    if a.get("keys").and_then(|v| v.as_bool()) == Some(true) {
        return Ok(json!({ "keys": rightpanel::keys_of(tpl) }));
    }
    let empty = Map::new();
    let tx = a.get("tx").and_then(|v| v.as_object()).unwrap_or(&empty);
    let s = a.get("s").and_then(|v| v.as_object()).unwrap_or(&empty);
    Ok(json!({ "html": rightpanel::expand("ui_panel", tpl, tx, s)? }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_build_and_stop_buttons_are_there() {
        for (name, _) in PANELS {
            let mut s = Map::new();
            for k in ["ovMin", "ovMax", "xyProbe", "tcSettings"] {
                s.insert(k.into(), json!(""));
            }
            let h = run(&json!({ "name": name, "tx": {}, "s": s })).unwrap();
            assert!(!h["html"].as_str().unwrap().contains('{'), "{name}");
        }
        assert!(tpl("spindlePanel").unwrap().contains(r#"<button id="sp-off" class="btn-secondary sp-stop""#));
        assert!(tpl("plotterSettings").unwrap().contains(r#"id="plt-send-stop""#));
        assert!(run(&json!({ "name": "nope", "keys": true })).is_err());
        assert!(run(&json!({ "name": "spindlePanel", "tx": {} })).is_err());
    }
}
