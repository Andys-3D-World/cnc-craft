//! KLEINE ABSCHNITTE DER RECHTEN SEITE (Spindel, Antasten, Laser-Ebenen, Plasma, Drehbank, Plotter, Rohteil, Orte …)
//! und die WERKZEUGLEISTEN (links, oben) als HTML. Die Vorlagen hier sind die einzige Fassung (früher
//! src/ui/panelTpl.ts und toolbarTpl.ts): hier ändern. tests/panelTplRust.test.ts prüft Namen, Texte und Listen.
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
        <label class="prop-row" style="cursor:pointer;" {tip:cam.shareCutsTip}><span>{T:cam.shareCuts}</span><input type="checkbox" id="laser-share" style="width:auto;"></label>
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
        <label class="prop-row" style="cursor:pointer;" {tip:cam.shareCutsTip}><span>{T:cam.shareCuts}</span><input type="checkbox" id="plasma-share" style="width:auto;"></label>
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
            <button id="plt-send-stop" type="button" class="btn-secondary job-stop" style="flex:1;" {tip:plt.send.stopTip}>⏹ {T:rp.stop}</button>
          </div>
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
          <option value="files" data-i18n="post.toolsFiles">One file per tool</option>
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
        <div id="macro-events"></div>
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
          <label class="prop-row only-mill" style="cursor:pointer;" {tip:sp.m8Tip}><span>{T:sp.m8}</span><input type="checkbox" id="sp-m8" style="width:auto;"></label>
          <div class="prop-row only-mill" {tip:sp.waitTip}>{T:sp.wait}<input type="number" id="sp-wait" min="0" max="60" step="0.5" class="prop-input"></div>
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
    ("leftBar", r##"
    <button id="tool-select" data-tool="select" class="btn-tool-icon active" {tip:tip.tool.select}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 3l13 8-6 1.5 3.5 6.5-2.5 1.3-3.5-6.5L5 18z"/></svg></button>
    <button id="tool-pan" data-tool="pan" class="btn-tool-icon" {tip:tip.tool.pan}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 12V6a1.5 1.5 0 013 0v5M11 11V4.5a1.5 1.5 0 013 0V11M14 11V5.5a1.5 1.5 0 013 0V13M8 12V9.5a1.5 1.5 0 00-3 0V14c0 4 3 7 7 7h1c3.5 0 5-2.5 5-6v-3"/></svg></button>
    <div class="strip-sep"></div>
    <div class="fly fly-left" data-fly="shapes">
    {s:fly.shapes}
    <div class="fly-menu"><button class="btn-tool-icon fly-item" data-tool="line" data-ico="line" {tip:tip.tool.line}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 19L19 5"/><circle cx="5" cy="19" r="1.6"/><circle cx="19" cy="5" r="1.6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="rect" data-ico="rect" {tip:tip.tool.rect}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="6" width="16" height="12" rx="1"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="circle" data-ico="circle" {tip:tip.tool.circle}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="8"/><path d="M12 12l5.6-5.6" stroke-dasharray="2 2" opacity=".7"/><circle cx="12" cy="12" r="1.3" fill="currentColor"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="ellipse" data-ico="ellipse" {tip:tip.tool.ellipse}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><ellipse cx="12" cy="12" rx="8.5" ry="6.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="polygon" data-ico="polygon" {tip:tip.tool.polygon}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3.5l7.5 4.3v8.4L12 20.5l-7.5-4.3V7.8z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="star" data-ico="star" {tip:tip.tool.star}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l2.8 5.8 6.2.9-4.5 4.4 1 6.4-5.5-3-5.5 3 1-6.4L3 9.7l6.2-.9z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="slot" data-ico="slot" {tip:tip.tool.slot}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="8" width="18" height="8" rx="4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="ring" data-ico="ring" {tip:tip.tool.ring}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="arc" data-ico="arc" {tip:tip.tool.arc}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 18a8 8 0 0116 0"/><circle cx="4" cy="18" r="1.4"/><circle cx="20" cy="18" r="1.4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="arcCenter" data-ico="arcCenter" {tip:tip.tool.arcCenter}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19 15a7 7 0 10-14 0"/><circle cx="12" cy="15" r="1.3" fill="currentColor"/><path d="M12 15l7 0" stroke-dasharray="1.5 1.8" opacity=".6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button></div>
  </div>
    <button id="tool-text" data-tool="text" class="btn-tool-icon" {tip:tip.tool.text}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 6V4.5h14V6M12 4.5V19.5M9 19.5h6"/></svg></button>
    <div class="fly fly-left" data-fly="curves">
    {s:fly.curves}
    <div class="fly-menu"><button class="btn-tool-icon fly-item" data-tool="pen" data-ico="pen" {tip:tip.tool.pen}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20c3-1 4-4 5-7s3-6 7-7"/><path d="M14 4l6 6-3 1-4-4z"/><circle cx="4" cy="20" r="1.4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="node" data-ico="node" {tip:tip.tool.node}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 18C7 9 13 7 19 6"/><rect x="3" y="16" width="4" height="4"/><rect x="17" y="4" width="4" height="4"/><path d="M9 9.5l-3-3" opacity=".6"/><circle cx="5.5" cy="6" r="1.4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="trim" data-ico="trim" {tip:tip.tool.trim}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12h4M17 12h4"/><path d="M7 12h10" stroke-dasharray="1.6 2.4" opacity=".55"/><path d="M7 4v16M17 4v16"/><path d="M10 9l4 6M14 9l-4 6" opacity=".85"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="extend" data-ico="extend" {tip:tip.tool.extend}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12h10"/><path d="M13 12h6" stroke-dasharray="1.6 2.4" opacity=".7"/><path d="M21 4v16"/><path d="M15 9l3 3-3 3"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="corner" data-ico="corner" {tip:tip.tool.corner}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 20V5h15" opacity=".3" stroke-dasharray="2 2"/><path d="M5 20v-6a9 9 0 019-9h6"/><circle cx="8.6" cy="8.6" r="1.4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button></div>
  </div>
    <div class="fly fly-left" data-fly="measure">
    {s:fly.measure}
    <div class="fly-menu"><button class="btn-tool-icon fly-item" data-tool="measure" data-ico="measure" {tip:tip.tool.measure}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 15.5l12-12 5 5-12 12z"/><path d="M7 12l2 2M10 9l1.5 1.5M13 6l2 2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="dim" data-ico="dim" {tip:tip.tool.dim}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7v10M20 7v10"/><path d="M4 12h16"/><path d="M7 9.5L4 12l3 2.5M17 9.5l3 2.5-3 2.5"/><path d="M10 6h4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="lineDim" data-ico="lineDim" {tip:tip.tool.lineDim}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20L20 8"/><path d="M4 13L16 4" /><path d="M4 13l2 2.5M16 4l1.8 2.4" /><circle cx="20" cy="8" r="1.6" fill="currentColor"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-tool-icon fly-item" data-tool="constrain" data-ico="constrain" {tip:tip.tool.constrain}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20h16M7 20V5"/><path d="M7 16h4v4"/><path d="M12 6l7 7M15 4l5 5" opacity=".7"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button></div>
  </div>
    <div class="strip-sep"></div>
    <div class="fly fly-left" data-fly="generators">
    <button class="btn-tool-icon fly-btn" data-fly-btn {tip:fly.generators}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/></svg><i class="fly-tri"></i></button>
    <div class="fly-menu fly-board"><div class="fly-col fly-col-boxes">
      <div class="fly-col-head" data-grp="boxes">{h:fly.grp.boxes}</div>
      <button class="btn-cmd fly-item" data-cmd="boxgen" {tip:tip.cmd.boxgen}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="shapeBox" {tip:tip.cmd.shapeBox}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 17C7.5 13.6 4 11 4 7.6 4 5.4 5.7 4 7.6 4 9.5 4 11 5 12 6.6 13 5 14.5 4 16.4 4 18.3 4 20 5.4 20 7.6 20 11 16.5 13.6 12 17z"/><path d="M4 7.600v4.5c0 3.4 3.5 6 8 9.4 4.5-3.4 8-6 8-9.400V7.6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="foldBox" {tip:tip.cmd.foldBox}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 10h14v10H5z"/><path d="M5 10L2.5 6h7L12 10l2.5-4h7L19 10"/><path d="M12 10v4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="birdhouse" {tip:tip.cmd.birdhouse}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 11L12 4l8.5 7"/><path d="M6 9.200V20h12V9.2"/><circle cx="12" cy="11.5" r="2.2"/><path d="M10 16.5h4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="candyHolder" {tip:tip.cmd.candyHolder}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="5"/><path d="M7.7 9.5L3 7v10l4.7-2.5M16.3 9.5L21 7v10l-4.7-2.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="shelf" {tip:tip.cmd.shelf}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 3v18M19 3v18M5 8h14M5 15h14"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="divider" {tip:tip.cmd.divider}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3.5" y="3.5" width="17" height="17" rx="2"/><path d="M9.3 3.5v17M14.7 3.5v17M3.5 12h17"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>
    </div><div class="fly-col fly-col-deco">
      <div class="fly-col-head" data-grp="deco">{h:fly.grp.deco}</div>
      <button class="btn-cmd fly-item" data-cmd="nameGen" {tip:tip.cmd.nameGen}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 14c2-5 4-8 5.2-8 1.6 0-.8 8 1 8 1.6 0 2.6-4 3.8-4 1.4 0-.4 4 1.2 4 1.4 0 2.8-2 4.8-3"/><path d="M3 19h18"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="ornament" {tip:tip.cmd.ornament}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="14" r="7"/><path d="M10.5 7.200V4.800h3v2.400M12 4.800V2.800M5.4 12.600c4.2 1.5 9 1.5 13.2 0"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="family" {tip:tip.cmd.family}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4.5h18M7 4.5V8M12 4.5V11M17 4.5V8"/><circle cx="7" cy="10.6" r="2.6"/><circle cx="17" cy="10.6" r="2.6"/><circle cx="12" cy="13.6" r="2.6"/><path d="M5 18.5h14"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="letterTopper" {tip:tip.cmd.letterTopper}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5" y="2.5" width="14" height="13" rx="6"/><path d="M9.5 12L12 6l2.5 6M10.4 10h3.200M12 15.5V22"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="wordTiles" {tip:tip.cmd.wordTiles}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="5" width="5.5" height="5.5" rx="1"/><rect x="9.250" y="5" width="5.5" height="5.5" rx="1"/><rect x="15.5" y="5" width="5.5" height="5.5" rx="1"/><rect x="9.250" y="13" width="5.5" height="5.5" rx="1"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="birth" {tip:tip.cmd.birth}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 15.5V4l7 8.5L19 4v11.5"/><path d="M12 21.5c-1.7-1.3-3-2.2-3-3.5a1.5 1.5 0 0 1 3-.5 1.5 1.5 0 0 1 3 .5c0 1.3-1.3 2.2-3 3.5z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="shadowBox" {tip:tip.cmd.shadowBox}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 21V11a8 8 0 0 1 16 0v10z"/><path d="M4 17c3-2.5 5-2.5 8-1s5 1.5 8-1"/><circle cx="14.5" cy="9.5" r="1.8"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="slotOrnament" {tip:tip.cmd.slotOrnament}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 2.5L18.5 13H15l4 7H5l4-7H5.5z"/><path d="M12 2.5V22"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="mandala" {tip:tip.cmd.mandala}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.4"/><path d="M12 9.600c-1.5-1.6-1.5-3.3 0-5 1.5 1.7 1.5 3.4 0 5zM12 14.400c1.5 1.6 1.5 3.3 0 5-1.5-1.7-1.5-3.4 0-5zM9.6 12c-1.6 1.5-3.3 1.5-5 0 1.7-1.5 3.4-1.5 5 0zM14.4 12c1.6-1.5 3.3-1.5 5 0-1.7 1.5-3.4 1.5-5 0z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="puzzle" {tip:tip.cmd.puzzle}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h4.2a2.3 2.3 0 1 1 4.6 0H17v4.2a2.3 2.3 0 1 1 0 4.6V20h-4.2a2.3 2.3 0 1 0-4.6 0H4z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="keychain" {tip:tip.cmd.keychain}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="7" cy="12" r="4"/><circle cx="7" cy="12" r="1.5"/><path d="M11 10h8a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-8"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="frame" {tip:tip.cmd.frame}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="2"/><rect x="7.5" y="7.5" width="9" height="9"/><path d="M7.5 15l3-3 2.5 2.5 1.5-1.5 2 2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>
    </div><div class="fly-col fly-col-tech">
      <div class="fly-col-head" data-grp="tech">{h:fly.grp.tech}</div>
      <button class="btn-cmd fly-item" data-cmd="gear" {tip:tip.cmd.gear}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.6 2.5h2.8l.5 2.4 1.9.8 2-1.4 2 2-1.4 2 .8 1.9 2.4.5v2.8l-2.4.5-.8 1.9 1.4 2-2 2-2-1.4-1.9.8-.5 2.4h-2.8l-.5-2.4-1.9-.8-2 1.4-2-2 1.4-2-.8-1.9-2.4-.5v-2.8l2.4-.5.8-1.9-1.4-2 2-2 2 1.4 1.9-.8z"/><path d="M10.6 9.4a2.8 2.8 0 1 0 2.8 0"/><path d="M11.2 8.6h1.6v2h-1.6z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="hinge" {tip:tip.cmd.hinge}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="1.5"/><path d="M8 5v5.5M8 13.5V19M12 8v8M16 5v5.5M16 13.5V19"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="joint" {tip:tip.cmd.joint}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4h9v4H8v4h4v4H8v4H3z"/><path d="M21 4h-6v4h-5v4h5v4h-5v4h11z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="scale" {tip:tip.cmd.scale}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="8" width="19" height="8" rx="1.5"/><path d="M6.5 8v3M10.5 8v4.5M14.5 8v3M18.5 8v4.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="vent" {tip:tip.cmd.vent}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3.5" width="18" height="17" rx="2"/><circle cx="8" cy="8.5" r="1.5"/><circle cx="16" cy="8.5" r="1.5"/><circle cx="12" cy="12" r="1.5"/><circle cx="8" cy="15.5" r="1.5"/><circle cx="16" cy="15.5" r="1.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="own" {tip:tip.cmd.own}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h9M17 7h3M4 12h3M11 12h9M4 17h11M19 17h1"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="17" r="2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="qrCode" {tip:tip.cmd.qrCode}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><path d="M5.8 5.8h1.4v1.4H5.8zM16.8 5.8h1.4v1.4h-1.4zM5.8 16.8h1.4v1.4H5.8z" fill="currentColor"/><path d="M14 14h3v3M21 14v7h-4M14 18v3"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="label" {tip:tip.cmd.label}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="7" width="18" height="10" rx="2"/><circle cx="6.8" cy="12" r="1.3"/><path d="M11 10.5h6M11 13.5h4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>
    </div></div>
  </div>
    <div class="fly fly-left" data-fly="extras">
    <button class="btn-tool-icon fly-btn" data-fly-btn {tip:fly.extras}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="8" width="18" height="12" rx="1.5"/><path d="M9 8V5.5h6V8M3 13h18M10.5 13v2h3v-2"/></svg><i class="fly-tri"></i></button>
    <div class="fly-menu fly-board"><div class="fly-col fly-col-prep">
      <div class="fly-col-head" data-grp="prep">{h:fly.grp.prep}</div>
      <button class="btn-cmd fly-item" data-cmd="nest" {tip:tip.cmd.nest}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="2.5" width="19" height="19" rx="1.5" stroke-dasharray="3 2.5"/><rect x="5.5" y="5.5" width="6" height="8" rx=".5"/><circle cx="16" cy="9" r="3"/><path d="M5.5 16.5h7l-2 2.5h-5zM14.5 15h4v4h-4z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="strips" {tip:tip.cmd.strips}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4.5" width="7" height="15" rx="1"/><rect x="14" y="4.5" width="7" height="15" rx="1"/><path d="M10 9h4M10 15h4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="surface" {tip:tip.cmd.surface}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="14" width="18" height="6" rx="1"/><path d="M5 11h14M5 8h14" stroke-dasharray="2 2"/><path d="M12 3v5M9.5 5.5 12 8l2.5-2.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="shapeLib" {tip:tip.cmd.shapeLib}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3.5l2.3 4.7 5.2.7-3.8 3.6.9 5.1L12 15.2l-4.6 2.4.9-5.1-3.8-3.6 5.2-.7z"/><circle cx="6" cy="19" r="2.2"/><rect x="15.5" y="16.8" width="4.4" height="4.4" rx="0.8"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="serial" {tip:tip.cmd.serial}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="6" width="19" height="12" rx="2"/><path d="M6.5 10.5l1.5-1v5.5M11 10a1.5 1.5 0 013 0c0 1.5-3 2.5-3 5h3M16.5 9.5h2.5l-1.5 2a1.6 1.6 0 11-1.3 2.6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="dimNames" {tip:tip.cmd.dimNames}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 8v8M21 8v8M3 12h18M6 9.5L3 12l3 2.5M18 9.5l3 2.5-3 2.5"/><path d="M9 6h6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="nodeGraph" {tip:tip.cmd.nodeGraph}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="4" width="7" height="5" rx="1.2"/><rect x="14.5" y="3" width="7" height="5" rx="1.2"/><rect x="14.5" y="15" width="7" height="5" rx="1.2"/><path d="M9.5 6.5c3 0 2-1 5-1M9.5 6.5c3 0 2 11 5 11"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="printCut" {tip:tip.cmd.printCut}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5" y="3" width="14" height="18" rx="1"/><path d="M3 6h4M5 4v4M17 18h4M19 16v4"/><circle cx="12" cy="12" r="3.2" stroke-dasharray="2 1.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="fontTest" {tip:tip.cmd.fontTest}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 18l4-12 4 12M5.5 14h5"/><path d="M15 8h6M18 8v10M16 18h4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>
    </div><div class="fly-col fly-col-ornate">
      <div class="fly-col-head" data-grp="ornate">{h:fly.grp.ornate}</div>
      <button class="btn-cmd fly-item" data-cmd="texture" {tip:tip.cmd.texture}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="1.5"/><path d="M4 10l6-6M4 16L16 4M6 20L20 6M12 20l8-8M18 20l2-2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="ridge" {tip:tip.cmd.ridge}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 19h18"/><path d="M5 19l7-12 7 12"/><path d="M12 7v12"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="moulding" {tip:tip.cmd.moulding}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 5h5c0 5 4 4 5 7s1 6 8 6"/><path d="M3 5v14h18"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>
    </div><div class="fly-col fly-col-check">
      <div class="fly-col-head" data-grp="check">{h:fly.grp.check}</div>
      <button class="btn-cmd fly-item" data-cmd="materialTest" {tip:tip.cmd.materialTest}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="5" height="5" rx=".6"/><rect x="9.5" y="3" width="5" height="5" rx=".6" fill="currentColor" fill-opacity=".35"/><rect x="16" y="3" width="5" height="5" rx=".6" fill="currentColor" fill-opacity=".7"/><rect x="3" y="9.5" width="5" height="5" rx=".6" fill="currentColor" fill-opacity=".2"/><rect x="9.5" y="9.5" width="5" height="5" rx=".6" fill="currentColor" fill-opacity=".5"/><rect x="16" y="9.5" width="5" height="5" rx=".6" fill="currentColor"/><path d="M3 19h18M18 17l3 2-3 2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="testCard" {tip:tip.cmd.testCard}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="1.5"/><path d="M3 9.5h18M9 9.5V20M15 9.5V20M3 14.8h18"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="view3d" {tip:tip.cmd.view3d}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/><path d="M18.5 3.5a3 3 0 012 2.5"/><path d="M20.5 6l.4-1.6-1.6.3"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="stlExport" {tip:tip.cmd.stlExport}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 15l8 4 8-4M4 15V9l8-4 8 4v6M12 19v-6M4 9l8 4 8-4"/><path d="M12 2v3"/><path d="M3 21h18"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>
    </div></div>
  </div>
    <div class="strip-sep strip-push"></div>
    <button data-click="btn-to-machine" class="btn-tool-icon btn-strip-action" {tip:rp.toMachineTip}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3h9l4 4v14H6z"/><path d="M15 3v4h4"/><path d="M10 11.5l-2 2.5 2 2.5M15 11.5l2 2.5-2 2.5"/></svg></button>
    <button data-click="btn-save-gcode" class="btn-tool-icon btn-strip-action" {tip:rp.saveGcodeTip}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M13 21H6V3h9l4 4v6"/><path d="M15 3v4h4"/><path d="M18 15v6M15.5 18.5l2.5 2.5 2.5-2.5"/></svg></button>
    <button data-click="btn-simulate" class="btn-tool-icon btn-strip-action" {tip:rp.simulateTip}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M10 8.5l5.5 3.5-5.5 3.5z"/></svg></button>
    <button data-click="btn-cost" class="btn-tool-icon btn-strip-action" {tip:cost.tip}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M15.5 8.6a4.2 4.2 0 100 6.8M7 10.6h6M7 13.4h6"/></svg></button>
  "##),
    ("editorBar", r##"
    <div class="tb-group">
      <div class="fly fly-down" data-fly="file">
    <button class="btn-cmd fly-btn fly-btn-text" data-fly-btn {tip:fly.file}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7.5V18a1 1 0 001 1h16a1 1 0 001-1V9a1 1 0 00-1-1h-8l-2-2.5H4a1 1 0 00-1 1z"/></svg>{T:fly.fileLabel}<i class="fly-tri"></i></button>
    <div class="fly-menu"><button class="btn-cmd fly-item" data-cmd="importFile" {tip:tip.cmd.importFile}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12M7 10l5 5 5-5"/><path d="M4 17v3h16v-3"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="reimport" {tip:tip.cmd.reimport}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 2v8M9 7l3 3 3-3"/><path d="M20 12.5a8 8 0 0 1-14.6 4.6M4 12.5a8 8 0 0 1 2.2-5.5"/><path d="M5 21v-4.2h4.2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="openProject" {tip:tip.cmd.openProject}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 7.5V18a1 1 0 001 1h16a1 1 0 001-1V9a1 1 0 00-1-1h-8l-2-2.5H4a1 1 0 00-1 1z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="recentProjects" {tip:tip.cmd.recentProjects}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="8.5"/><path d="M12 7v5l3.5 2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="saveProject" {tip:tip.cmd.saveProject}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 4h11l3 3v12a1 1 0 01-1 1H6a1 1 0 01-1-1z"/><path d="M8 4v5h7V4M8 20v-6h8v6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="exportVector" {tip:tip.cmd.exportVector}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 15V3M7 8l5-5 5 5"/><path d="M4 17v3h16v-3"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><div class="fly-sep"></div><button id="btn-clear-canvas" class="btn-cmd fly-item fly-danger" {tip:tip.clearAll}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4.5h6V7M6.5 7l1 13h9l1-13"/><path d="M10 11v6M14 11v6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button></div>
  </div>
      <button id="btn-cmd-search" class="btn-cmd" {tip:tip.cmdSearch}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="10.5" cy="10.5" r="6.5"/><path d="M15.5 15.5L21 21"/></svg></button>
      <button data-cmd="cmdLine" class="btn-cmd" {tip:tip.cmd.cmdLine}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="1.5"/><path d="M7 9l3 3-3 3M12 15h5"/></svg></button>
    </div>
    <div class="tb-group">
      <button data-cmd="undo" class="btn-cmd" {tip:tip.cmd.undo}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 010 12h-3"/></svg></button>
      <button data-cmd="redo" class="btn-cmd" {tip:tip.cmd.redo}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 14l5-5-5-5"/><path d="M20 9H10a6 6 0 000 12h3"/></svg></button>
    </div>
    <div class="tb-group">
      <button data-cmd="copy" class="btn-cmd" {tip:tip.cmd.copy}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="8" y="8" width="12" height="12" rx="1.5"/><path d="M16 8V5a1 1 0 00-1-1H5a1 1 0 00-1 1v10a1 1 0 001 1h3"/></svg></button>
      <button data-cmd="paste" class="btn-cmd" {tip:tip.cmd.paste}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="5" y="5" width="14" height="16" rx="1.5"/><path d="M9 5V3.5h6V5M9 11h6M9 15h4"/></svg></button>
      <button data-cmd="duplicateDialog" class="btn-cmd" {tip:tip.cmd.duplicateDialog}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="11" height="11" rx="1.5"/><rect x="9" y="9" width="11" height="11" rx="1.5"/></svg></button>
      <button data-cmd="delete" class="btn-cmd" {tip:tip.cmd.delete}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
      <button data-cmd="selectAll" class="btn-cmd" {tip:tip.cmd.selectAll}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="1" stroke-dasharray="3 2.5"/><rect x="8.5" y="8.5" width="7" height="7"/></svg></button>
      <div class="fly fly-down" data-fly="selectSim">
    <button class="btn-cmd fly-btn" data-fly-btn {tip:fly.selectSim}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="8" height="8" rx="1" stroke-dasharray="2 1.6"/><rect x="13" y="12" width="8" height="8" rx="1" stroke-dasharray="2 1.6"/><path d="M11 12l2 0" opacity=".6"/></svg><i class="fly-tri"></i></button>
    <div class="fly-menu"><button class="btn-cmd fly-item" data-cmd="selectOpen" {tip:tip.cmd.selectOpen}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 18C7 8 11 8 14 12s4 3 6-2"/><circle cx="4" cy="18" r="1.7"/><circle cx="20" cy="10" r="1.7"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="selectSameLayer" {tip:tip.cmd.selectSameLayer}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l9 5-9 5-9-5z"/><path d="M3 12.5l9 5 9-5M3 16.5l9 5 9-5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="selectSameSize" {tip:tip.cmd.selectSameSize}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="7" width="7" height="10" rx="1"/><rect x="14" y="7" width="7" height="10" rx="1"/><path d="M3 21h7M14 21h7M3 3h18" opacity=".7"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button></div>
  </div>
    </div>
    <div class="tb-group">
      <button data-cmd="group" class="btn-cmd" {tip:tip.cmd.group}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3.5" y="3.5" width="17" height="17" rx="1" stroke-dasharray="3 2.5"/><rect x="7" y="7" width="5" height="5"/><circle cx="15" cy="15" r="2.7"/></svg></button>
      <button data-cmd="ungroup" class="btn-cmd" {tip:tip.cmd.ungroup}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="7" height="7"/><circle cx="16.5" cy="16.5" r="3.5"/><path d="M14 4h6v6M4 14v6h6" stroke-dasharray="2.5 2"/></svg></button>
    </div>
    <div class="tb-group">
      <div class="fly fly-down" data-fly="combine">
    <button class="btn-cmd fly-btn" data-fly-btn {tip:fly.combine}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14.5 9.5A5.5 5.5 0 109.5 14.5 5.5 5.5 0 1014.5 9.5z" fill="currentColor" fill-opacity=".25"/></svg><i class="fly-tri"></i></button>
    <div class="fly-menu"><button class="btn-cmd fly-item" data-cmd="boolUnion" {tip:tip.cmd.boolUnion}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14.5 9.5A5.5 5.5 0 109.5 14.5 5.5 5.5 0 1014.5 9.5z" fill="currentColor" fill-opacity=".25"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="boolSubtract" {tip:tip.cmd.boolSubtract}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14.5 9.5A5.5 5.5 0 109.5 14.5 5.5 5.5 0 0114.5 9.5z" fill="currentColor" fill-opacity=".25"/><circle cx="15" cy="15" r="5.5" stroke-dasharray="2.5 2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="boolIntersect" {tip:tip.cmd.boolIntersect}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="9" cy="9" r="5.5" stroke-dasharray="2.5 2"/><circle cx="15" cy="15" r="5.5" stroke-dasharray="2.5 2"/><path d="M14.5 9.5A5.5 5.5 0 009.5 14.5 5.5 5.5 0 0014.5 9.5z" fill="currentColor" fill-opacity=".45"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="splitByLine" {tip:tip.cmd.splitByLine}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="6" width="16" height="12" rx="1.5"/><path d="M15 3L9 21" stroke-dasharray="3 2"/><path d="M17.5 4.5l1.5-1.5M6.5 19.5L5 21"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="weldScore" {tip:tip.cmd.weldScore}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 17c1.5-5 3-9 5.5-9S12 12 14 12s3-4 6-4"/><path d="M9.5 8c-1 3-1.5 6-1 9" stroke-dasharray="1.6 1.6" opacity=".7"/><path d="M14 12c1 2 2.5 4 4.5 4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button></div>
  </div>
      <div class="fly fly-down" data-fly="edit">
    <button class="btn-cmd fly-btn" data-fly-btn {tip:fly.edit}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="8" y="8" width="8" height="8" rx="1"/><rect x="4" y="4" width="16" height="16" rx="4" stroke-dasharray="3 2"/></svg><i class="fly-tri"></i></button>
    <div class="fly-menu fly-board"><div class="fly-col fly-col-outline">
      <div class="fly-col-head" data-grp="outline">{h:fly.grp.outline}</div>
      <button class="btn-cmd fly-item" data-cmd="offset" {tip:tip.cmd.offset}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="8" y="8" width="8" height="8" rx="1"/><rect x="4" y="4" width="16" height="16" rx="4" stroke-dasharray="3 2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="fillet" {tip:tip.cmd.fillet}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 20V12a7 7 0 017-7h8"/><path d="M5 9V5h4" stroke-dasharray="2 2" opacity=".6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="heal" {tip:tip.cmd.heal}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 5H6a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-3"/><path d="M12 3v5M12 11v2" stroke-dasharray="2 1.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="thickness" {tip:tip.cmd.thickness}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 8h6v5h4V8h8M3 16h18"/><path d="M11 3v3M8.5 4.5L11 6l2.5-1.5"/><path d="M9 13V8M13 13V8"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="dogbone" {tip:tip.cmd.dogbone}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4v16h18V4"/><path d="M7 4v8a1 1 0 001 1h8a1 1 0 001-1V4"/><circle cx="7.6" cy="12.4" r="1.8"/><circle cx="16.4" cy="12.4" r="1.8"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="centerFix" {tip:tip.cmd.centerFix}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3.5" y="3.5" width="17" height="17" rx="1.5"/><circle cx="12" cy="12" r="3.5"/><path d="M12 6v2.5M12 15.5V18M6 12h2.5M15.5 12H18" stroke-dasharray="1.5 1.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>
    </div><div class="fly-col fly-col-parts">
      <div class="fly-col-head" data-grp="parts">{h:fly.grp.parts}</div>
      <button class="btn-cmd fly-item" data-cmd="array" {tip:tip.cmd.array}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="5" height="5" rx=".8"/><rect x="9.5" y="3" width="5" height="5" rx=".8"/><rect x="16" y="3" width="5" height="5" rx=".8"/><rect x="3" y="9.5" width="5" height="5" rx=".8"/><rect x="9.5" y="9.5" width="5" height="5" rx=".8"/><rect x="16" y="9.5" width="5" height="5" rx=".8"/><rect x="3" y="16" width="5" height="5" rx=".8"/><rect x="9.5" y="16" width="5" height="5" rx=".8"/><rect x="16" y="16" width="5" height="5" rx=".8"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="copiesOnPath" {tip:tip.cmd.copiesOnPath}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 18c4-10 14-10 18-2" stroke-dasharray="2 2.5" opacity=".6"/><rect x="3" y="12" width="4" height="4" rx=".7"/><rect x="10" y="6.5" width="4" height="4" rx=".7"/><rect x="17" y="10" width="4" height="4" rx=".7"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="patternFill" {tip:tip.cmd.patternFill}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M8 7.5l1 1.8 2-.1-1.2 1.6.8 1.9-2-.6-1.5 1.3.1-2L5.5 10.3l2-.6zM15.5 12l.8 1.4 1.6-.1-1 1.3.6 1.5-1.6-.5-1.2 1 .1-1.6-1.3-.9 1.6-.5z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="tiles" {tip:tip.cmd.tiles}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="8" height="7" rx="1"/><rect x="13" y="4" width="8" height="7" rx="1"/><rect x="3" y="13" width="8" height="7" rx="1"/><rect x="13" y="13" width="8" height="7" rx="1" stroke-dasharray="2 1.6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="seamSplit" {tip:tip.cmd.seamSplit}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 5h8v5a2 2 0 100 4v5H3z"/><path d="M13 5h8v14h-8v-5a2 2 0 110-4z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="longBoard" {tip:tip.cmd.longBoard}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 9h20v6H2zM9 9v6M16 9v6"/><circle cx="5.500" cy="12" r="1" fill="currentColor"/><circle cx="12.500" cy="12" r="1"/><circle cx="19" cy="12" r="1"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="splitParts" {tip:tip.cmd.splitParts}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="5" width="8" height="14" rx="1"/><circle cx="7" cy="12" r="1.8"/><rect x="13" y="5" width="8" height="14" rx="1"/><circle cx="17" cy="12" r="1.8"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="relief" {tip:tip.cmd.relief}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 19h18"/><path d="M3 19l5-9 3.5 5 3-7L21 19"/><path d="M12.5 5.5l1.5-2 1.500 2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="keepOut" {tip:tip.cmd.keepOut}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="1" stroke-dasharray="3 2"/><path d="M8 8l8 8M16 8l-8 8"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>
    </div><div class="fly-col fly-col-paths">
      <div class="fly-col-head" data-grp="paths">{h:fly.grp.paths}</div>
      <button class="btn-cmd fly-item" data-cmd="joinLines" {tip:tip.cmd.joinLines}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 17l5-8"/><path d="M15 9l5 8"/><path d="M9 9h6" stroke-dasharray="2 2"/><circle cx="9" cy="9" r="1.4"/><circle cx="15" cy="9" r="1.4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="explode" {tip:tip.cmd.explode}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 18l4-6M10 9l4 0M16 12l4 6"/><circle cx="12" cy="12" r="1" fill="currentColor"/><path d="M12 4v2M5 6l1.5 1.5M19 6l-1.5 1.5" opacity=".6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="textOnPath" {tip:tip.cmd.textOnPath}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 19C6 9 18 9 21 19" stroke-dasharray="2 2.5"/><path d="M6.5 11L5 6.5l4.5-1.2M7.2 5.9l1.3 4.3M12 8V3.5M10 3.5h4M17 12l1.8-4.2M15.5 6.5l4.2 1.7"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="simplify" {tip:tip.cmd.simplify}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 17c2-1 2-4 4-4s2 2 3 2 2-6 4-6 2 3 3 3 2-3 4-3" stroke-dasharray="1.4 2"/><path d="M3 17l7-2 4-6 7-1"/><circle cx="3" cy="17" r="1.3"/><circle cx="14" cy="9" r="1.3"/><circle cx="21" cy="8" r="1.3"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="perforate" {tip:tip.cmd.perforate}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12h3.5M9 12h3.5M15 12h3.5M21 12h0"/><path d="M4 6h16M4 18h16" opacity=".35"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="stencilBridge" {tip:tip.cmd.stencilBridge}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="3.6"/><path d="M11 3.6v4.9M13 3.6v4.9" opacity=".9"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="dedupe" {tip:tip.cmd.dedupe}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 8h18"/><path d="M3 12h18" stroke-dasharray="2 2.2" opacity=".55"/><path d="M9 17l6 5M15 17l-6 5" transform="translate(0 -2)"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="cutStart" {tip:tip.cmd.cutStart}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="6" width="16" height="12" rx="1.5"/><circle cx="4" cy="12" r="2.6" fill="currentColor"/><path d="M12 6h5M15 3.5L17.5 6 15 8.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="reverseDir" {tip:tip.cmd.reverseDir}><span class="fly-chip"><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 9h13M14 5.5L17.5 9 14 12.5"/><path d="M20 15H7M10 11.5L6.5 15l3.5 3.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>
    </div></div>
  </div>
      <div class="fly fly-down" data-fly="image">
    <button class="btn-cmd fly-btn" data-fly-btn {tip:fly.image}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3.5" y="4.5" width="17" height="15" rx="1.5" stroke-dasharray="2.5 2" opacity=".55"/><path d="M12 7.5l1.6 3.2 3.5.5-2.5 2.5.6 3.5L12 15.6l-3.2 1.6.6-3.5-2.5-2.5 3.5-.5z"/></svg><i class="fly-tri"></i></button>
    <div class="fly-menu"><button class="btn-cmd fly-item" data-cmd="imageMask" {tip:tip.cmd.imageMask}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3.5" y="4.5" width="17" height="15" rx="1.5" stroke-dasharray="2.5 2" opacity=".55"/><path d="M12 7.5l1.6 3.2 3.5.5-2.5 2.5.6 3.5L12 15.6l-3.2 1.6.6-3.5-2.5-2.5 3.5-.5z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="imageSplit" {tip:tip.cmd.imageSplit}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3.5" y="4.5" width="17" height="15" rx="1.5"/><path d="M12 3v18M2 12h20" stroke-dasharray="2.5 2"/><circle cx="8" cy="8.5" r="1.4"/><path d="M14 18l2.5-3 2 2.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="toImage" {tip:tip.cmd.toImage}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 16l6-11 6 11z"/><rect x="11" y="10" width="10" height="10" rx="1" fill="currentColor" fill-opacity=".25"/><path d="M13 18l2.5-3 2 2 1.5-1.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button></div>
  </div>
      <div class="fly fly-down" data-fly="transform">
    <button class="btn-cmd fly-btn" data-fly-btn {tip:fly.transform}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5v5h5"/><path d="M4.5 10A8 8 0 1112 20"/></svg><i class="fly-tri"></i></button>
    <div class="fly-menu"><button class="btn-cmd fly-item" data-cmd="rotateLeft" {tip:tip.cmd.rotateLeft}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5v5h5"/><path d="M4.5 10A8 8 0 1112 20"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="rotateRight" {tip:tip.cmd.rotateRight}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 5v5h-5"/><path d="M19.5 10A8 8 0 1012 20"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="mirrorH" {tip:tip.cmd.mirrorH}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v18" stroke-dasharray="2 2"/><path d="M9 7L4 17h5zM15 7l5 10h-5z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="mirrorV" {tip:tip.cmd.mirrorV}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12h18" stroke-dasharray="2 2"/><path d="M7 9L17 4v5zM7 15l10 5v-5z"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="shear" {tip:tip.cmd.shear}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 5h13l-5 14H3z"/><path d="M3 5v14" stroke-dasharray="1.5 2" opacity=".6"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="scaleRef" {tip:tip.cmd.scaleRef}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="10" width="8" height="8" rx="1"/><rect x="4" y="4" width="16" height="14" rx="1" stroke-dasharray="2 2" opacity=".6"/><path d="M12 10l6-4M15 6h3v3"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="stretch" {tip:tip.cmd.stretch}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h9v10H4z"/><path d="M13 7h5v10h-5" stroke-dasharray="2 2"/><path d="M15 12h6M19 10l2 2-2 2"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button></div>
  </div>
      <div class="fly fly-down" data-fly="align">
    <button class="btn-cmd fly-btn" data-fly-btn {tip:fly.align}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v18"/><rect x="5" y="6" width="14" height="4"/><rect x="8" y="14" width="8" height="4"/></svg><i class="fly-tri"></i></button>
    <div class="fly-menu"><button class="btn-cmd fly-item" data-cmd="alignLeft" {tip:tip.cmd.alignLeft}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 3v18"/><rect x="7" y="6" width="12" height="4"/><rect x="7" y="14" width="7" height="4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="alignCenterH" {tip:tip.cmd.alignCenterH}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v18"/><rect x="5" y="6" width="14" height="4"/><rect x="8" y="14" width="8" height="4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="alignRight" {tip:tip.cmd.alignRight}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 3v18"/><rect x="5" y="6" width="12" height="4"/><rect x="10" y="14" width="7" height="4"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="alignTop" {tip:tip.cmd.alignTop}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4h18"/><rect x="6" y="7" width="4" height="12"/><rect x="14" y="7" width="4" height="7"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="alignCenterV" {tip:tip.cmd.alignCenterV}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12h18"/><rect x="6" y="5" width="4" height="14"/><rect x="14" y="8" width="4" height="8"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="alignBottom" {tip:tip.cmd.alignBottom}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 20h18"/><rect x="6" y="5" width="4" height="12"/><rect x="14" y="10" width="4" height="7"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="distributeH" {tip:tip.cmd.distributeH}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 4v16M21 4v16"/><rect x="9.5" y="7" width="5" height="10" rx="1"/><path d="M5.5 12h2.5M16 12h2.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button><button class="btn-cmd fly-item" data-cmd="distributeV" {tip:tip.cmd.distributeV}><span class="fly-chip"><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 3h16M4 21h16"/><rect x="7" y="9.5" width="10" height="5" rx="1"/><path d="M12 5.5V8M12 16v2.5"/></svg></span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button></div>
  </div>
    </div>
    <div class="tb-group">
      <button data-cmd="zoomFit" class="btn-cmd" {tip:tip.cmd.zoomFit}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/><rect x="8.5" y="8.5" width="7" height="7"/></svg></button>
      <button id="btn-design3d" type="button" class="btn-cmd btn-d3 not-lathe" {tip:d3.tip}>3D</button>
      <button data-cmd="extrude" class="btn-cmd" {tip:tip.cmd.extrude}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 15l7 4 7-4"/><path d="M5 15V9l7-4 7 4v6" opacity=".55"/><path d="M12 19v-6M12 13l7-4M12 13L5 9" opacity=".55"/><path d="M12 3v6M9.5 5.5L12 3l2.5 2.5"/></svg></button>
      <button id="btn-place-free" class="btn-cmd" {tip:stock.placeTip}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="1.5" stroke-dasharray="3 2.5"/><path d="M3 12h6M12 3v6" opacity=".5"/><rect x="12.5" y="12.5" width="6" height="6"/><path d="M7 7l4.5 4.5M11.5 8.5v3h-3"/></svg></button>
    </div>
    <div class="tb-group tb-options">
      <label class="tb-opt" {tip:tip.material}>🪵
        <select id="opt-material" class="tb-sel">
          <option value="off">{T:mat3d.off}</option>
          {s:matOpts}
        </select></label>
      <label class="tb-opt" {tip:tip.showTools}>
        <input type="checkbox" id="opt-show-tools"><svg class="ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 3h6v6H9z"/><path d="M9.5 9l-.5 9 3 3 3-3-.5-9"/><path d="M9.3 12.5l5.4-2M9.2 16l5.6-2.2"/></svg></label>
      <label class="tb-opt" {tip:tip.snapObjects}>
        <input type="checkbox" id="opt-snap-objects"><svg class="ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 4v8a6 6 0 0012 0V4h-4v8a2 2 0 01-4 0V4z"/><path d="M6 7.5h4M14 7.5h4"/></svg></label>
      <label class="tb-opt" {tip:tip.ortho}>
        <input type="checkbox" id="opt-ortho"><span class="tb-lbl">90°</span></label>
      <label class="tb-opt" {tip:tip.snapGrid}>
        <input type="checkbox" id="opt-snap-grid"><svg class="ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="4" width="16" height="16"/><path d="M4 9.3h16M4 14.6h16M9.3 4v16M14.6 4v16"/></svg>
        <input type="number" id="opt-grid-step" data-unit="mm" min="0.1" step="0.5" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="rect" {tip:tip.rectRadius}>
        <svg class="ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="6" width="16" height="12" rx="1"/></svg><span class="tb-lbl">R</span><input type="number" id="opt-rect-radius" data-unit="mm" min="0" step="0.5" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="star" {tip:tip.starTips}>
        <svg class="ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l2.8 5.8 6.2.9-4.5 4.4 1 6.4-5.5-3-5.5 3 1-6.4L3 9.7l6.2-.9z"/></svg><input type="number" id="opt-star-tips" min="3" max="100" step="1" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="star" {tip:tip.starInner}>
        <span class="tb-lbl">%</span><input type="number" id="opt-star-inner" min="5" max="95" step="5" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="ring" {tip:tip.ringWall}>
        <svg class="ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="4"/></svg><input type="number" id="opt-ring-wall" data-unit="mm" min="0.01" step="0.5" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="corner" {tip:tip.cornerSize}>
        <svg class="ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 20V5h15" opacity=".3" stroke-dasharray="2 2"/><path d="M5 20v-6a9 9 0 019-9h6"/><circle cx="8.6" cy="8.6" r="1.4"/></svg><span class="tb-lbl">R</span><input type="number" id="opt-corner-size" data-unit="mm" min="0.01" step="0.5" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="corner" {tip:tip.cornerChamfer}>
        <input type="checkbox" id="opt-corner-chamfer"><span class="tb-lbl">{T:corner.chamferShort}</span></label>
      <label class="tb-opt tb-opt-tool" data-for="constrain" {tip:tip.conKind}>
        <svg class="ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20h16M7 20V5"/><path d="M7 16h4v4"/><path d="M12 6l7 7M15 4l5 5" opacity=".7"/></svg><select id="opt-con-kind" class="tb-sel">
          <option value="h">{T:con.k.h}</option><option value="v">{T:con.k.v}</option><option value="par">{T:con.k.par}</option><option value="perp">{T:con.k.perp}</option><option value="eq">{T:con.k.eq}</option><option value="len">{T:con.k.len}</option><option value="ang">{T:con.k.ang}</option><option value="coin">{T:con.k.coin}</option><option value="on">{T:con.k.on}</option><option value="fix">{T:con.k.fix}</option><option value="tan">{T:con.k.tan}</option><option value="conc">{T:con.k.conc}</option>
        </select></label>
      <label class="tb-opt tb-opt-tool" data-for="polygon" {tip:tip.polySides}>
        <svg class="ico" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3.5l7.5 4.3v8.4L12 20.5l-7.5-4.3V7.8z"/></svg><input type="number" id="opt-poly-sides" min="3" max="100" step="1" class="tb-num"></label>
    </div>
  "##),
    ("placeButton", r##"<button id="btn-place-free" class="btn-cmd" {tip:stock.placeTip}><svg class="ico" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="1.5" stroke-dasharray="3 2.5"/><path d="M3 12h6M12 3v6" opacity=".5"/><rect x="12.5" y="12.5" width="6" height="6"/><path d="M7 7l4.5 4.5M11.5 8.5v3h-3"/></svg></button>"##),
    ("flyBtn.shapes.line", r##"<button class="btn-tool-icon fly-btn" data-tool="line" data-fly-btn {tip:fly.shapes}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 19L19 5"/><circle cx="5" cy="19" r="1.6"/><circle cx="19" cy="5" r="1.6"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.shapes.rect", r##"<button class="btn-tool-icon fly-btn" data-tool="rect" data-fly-btn {tip:fly.shapes}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="4" y="6" width="16" height="12" rx="1"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.shapes.circle", r##"<button class="btn-tool-icon fly-btn" data-tool="circle" data-fly-btn {tip:fly.shapes}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="8"/><path d="M12 12l5.6-5.6" stroke-dasharray="2 2" opacity=".7"/><circle cx="12" cy="12" r="1.3" fill="currentColor"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.shapes.ellipse", r##"<button class="btn-tool-icon fly-btn" data-tool="ellipse" data-fly-btn {tip:fly.shapes}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><ellipse cx="12" cy="12" rx="8.5" ry="6.5"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.shapes.polygon", r##"<button class="btn-tool-icon fly-btn" data-tool="polygon" data-fly-btn {tip:fly.shapes}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3.5l7.5 4.3v8.4L12 20.5l-7.5-4.3V7.8z"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.shapes.star", r##"<button class="btn-tool-icon fly-btn" data-tool="star" data-fly-btn {tip:fly.shapes}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3l2.8 5.8 6.2.9-4.5 4.4 1 6.4-5.5-3-5.5 3 1-6.4L3 9.7l6.2-.9z"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.shapes.slot", r##"<button class="btn-tool-icon fly-btn" data-tool="slot" data-fly-btn {tip:fly.shapes}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="8" width="18" height="8" rx="4"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.shapes.ring", r##"<button class="btn-tool-icon fly-btn" data-tool="ring" data-fly-btn {tip:fly.shapes}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="4"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.shapes.arc", r##"<button class="btn-tool-icon fly-btn" data-tool="arc" data-fly-btn {tip:fly.shapes}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 18a8 8 0 0116 0"/><circle cx="4" cy="18" r="1.4"/><circle cx="20" cy="18" r="1.4"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.shapes.arcCenter", r##"<button class="btn-tool-icon fly-btn" data-tool="arcCenter" data-fly-btn {tip:fly.shapes}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19 15a7 7 0 10-14 0"/><circle cx="12" cy="15" r="1.3" fill="currentColor"/><path d="M12 15l7 0" stroke-dasharray="1.5 1.8" opacity=".6"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.curves.pen", r##"<button class="btn-tool-icon fly-btn" data-tool="pen" data-fly-btn {tip:fly.curves}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20c3-1 4-4 5-7s3-6 7-7"/><path d="M14 4l6 6-3 1-4-4z"/><circle cx="4" cy="20" r="1.4"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.curves.node", r##"<button class="btn-tool-icon fly-btn" data-tool="node" data-fly-btn {tip:fly.curves}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 18C7 9 13 7 19 6"/><rect x="3" y="16" width="4" height="4"/><rect x="17" y="4" width="4" height="4"/><path d="M9 9.5l-3-3" opacity=".6"/><circle cx="5.5" cy="6" r="1.4"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.curves.trim", r##"<button class="btn-tool-icon fly-btn" data-tool="trim" data-fly-btn {tip:fly.curves}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12h4M17 12h4"/><path d="M7 12h10" stroke-dasharray="1.6 2.4" opacity=".55"/><path d="M7 4v16M17 4v16"/><path d="M10 9l4 6M14 9l-4 6" opacity=".85"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.curves.extend", r##"<button class="btn-tool-icon fly-btn" data-tool="extend" data-fly-btn {tip:fly.curves}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12h10"/><path d="M13 12h6" stroke-dasharray="1.6 2.4" opacity=".7"/><path d="M21 4v16"/><path d="M15 9l3 3-3 3"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.curves.corner", r##"<button class="btn-tool-icon fly-btn" data-tool="corner" data-fly-btn {tip:fly.curves}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 20V5h15" opacity=".3" stroke-dasharray="2 2"/><path d="M5 20v-6a9 9 0 019-9h6"/><circle cx="8.6" cy="8.6" r="1.4"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.measure.measure", r##"<button class="btn-tool-icon fly-btn" data-tool="measure" data-fly-btn {tip:fly.measure}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 15.5l12-12 5 5-12 12z"/><path d="M7 12l2 2M10 9l1.5 1.5M13 6l2 2"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.measure.dim", r##"<button class="btn-tool-icon fly-btn" data-tool="dim" data-fly-btn {tip:fly.measure}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7v10M20 7v10"/><path d="M4 12h16"/><path d="M7 9.5L4 12l3 2.5M17 9.5l3 2.5-3 2.5"/><path d="M10 6h4"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.measure.lineDim", r##"<button class="btn-tool-icon fly-btn" data-tool="lineDim" data-fly-btn {tip:fly.measure}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20L20 8"/><path d="M4 13L16 4" /><path d="M4 13l2 2.5M16 4l1.8 2.4" /><circle cx="20" cy="8" r="1.6" fill="currentColor"/></svg><i class="fly-tri"></i></button>"##),
    ("flyBtn.measure.constrain", r##"<button class="btn-tool-icon fly-btn" data-tool="constrain" data-fly-btn {tip:fly.measure}><svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20h16M7 20V5"/><path d="M7 16h4v4"/><path d="M12 6l7 7M15 4l5 5" opacity=".7"/></svg><i class="fly-tri"></i></button>"##),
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
            for k in ["ovMin", "ovMax", "xyProbe", "tcSettings", "fly.shapes", "fly.curves", "fly.measure", "matOpts"] {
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
