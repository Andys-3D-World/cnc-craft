//! SIMULATIONS-REITER ALS RUST-FENSTER – vorher initSimulation in src/sim/simulation.ts (gleiche Kennungen, Klassen und Texte).
//!
//! Zeigt G-Code als 3D-Bahnen und spielt ihn ab – vor dem Fräsen (aus der Zeichnung oder einer geladenen Datei) und live
//! während des echten Jobs. Tasten (wenn der Reiter offen ist): Leertaste = Abspielen/Pause, Pos1/Ende = Anfang/Ende,
//! Pfeil links/rechts = eine Bewegung zurück/vor. Bahn anklicken = passende G-Code-Zeile; Zeile anklicken = ihre Bahn.
//! G-Code bearbeiten (✏️): Zeilen ändern, löschen, einfügen, Rückgängig; „Übernehmen“ macht den Text zum Job. Läuft der Job
//! schon, darf nur geändert werden, was die Maschine noch nicht bekommen hat (liveEditFloor) – mit Rückfrage.
//!
//! Hier: der ganze Reiter, Abspielen (Zeit, Anhalten, Vorschub-Regler), Live-Folgen der gemeldeten Maschinen-Position,
//! G-Code-Liste (nur sichtbare Zeilen), Bearbeiten mit Rückgängig, Hinweise, Warnungen, Materialdicke ohne Angabe
//! (auto_thickness) und die Knöpfe. Beim Aufrufer (host) bleiben die 3D-Ansichten (SimView, LatheView, LiveCarve), das
//! Einlesen des G-Codes, Zeit-Rechnungen des Programms und alles, was zur Maschine geht: Überschreibungen (setOverride),
//! Ändern des laufenden Jobs (patchRunningJob), Job laden, Fortsetzen-Fenster. Start/Pause/Stopp klicken die Knöpfe der
//! Job-Leiste – wie bisher. G-Code aus Dateien ist fremder Text: nur maskiert (lineHtml, esc) im Fenster.
use crate::fixw::{arr, fixed, get, js_str, mcall, num, obj, storage, Host};
use js_sys::{Array, Float64Array, Function, JsString, Math, Promise, Reflect, RegExp, WeakSet};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{Element, Event, HtmlCanvasElement, HtmlElement, HtmlInputElement, HtmlSelectElement, KeyboardEvent};

const ROW_H: f64 = 18.0;
const SPEEDS: [f64; 9] = [1.0, 2.0, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 1000.0];
/// mm: so nah muss die gemeldete Position an einer Bahn liegen
const LIVE_TOL: f64 = 0.1;
/// s: Zeitkonstante, mit der die Anzeige dem Ziel folgt
const LIVE_EASE: f64 = 0.12;
/// so viele Fahrten rechnet die Drehansicht höchstens (danach nur Bahnen)
const LATHE_MAX: f64 = 20000.0;
/// höchste Liste in Pixeln (WebKit erlaubt 2²⁵) – darüber wird die Scroll-Lage auf die Zeilen umgerechnet
const LIST_MAX_H: f64 = 8_000_000.0;
const KEY_MATERIAL: &str = "cnc_craft_sim_material";
const KEY_MACHINE: &str = "cnc_craft_sim_machine";
const MOVE_RAPID: f64 = 0.0;
const MOVE_CUT: f64 = 1.0;

// ------------------------------------------------------------------ Helfer

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
fn esc_attr(s: &str) -> String {
    esc_html(s).replace('"', "&quot;")
}
/// esc() aus setupSheet.ts
fn esc(s: &str) -> String {
    esc_attr(s).replace('\'', "&#39;")
}
/// `String(v)`
fn jstr(v: &JsValue) -> String {
    if let Some(s) = v.as_string() {
        return s;
    }
    if let Some(n) = v.as_f64() {
        return js_str(n);
    }
    Reflect::get(&js_sys::global(), &"String".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|s| s.as_string())
        .unwrap_or_default()
}
fn none(v: &JsValue) -> bool {
    v.is_null() || v.is_undefined()
}
/// `a[i]` als Zahl (Listen des Programms; außerhalb = NaN wie undefined)
fn ix(a: &JsValue, i: f64) -> f64 {
    Reflect::get(a, &JsValue::from_f64(i))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(f64::NAN)
}
fn len(a: &JsValue) -> f64 {
    num(a, "length")
}
/// Math.max / Math.min (NaN bleibt NaN)
fn nmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}
fn nmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else {
        b
    }
}
/// Zahl ist „wahr“ (nicht 0, nicht NaN)
fn yes(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}
fn now() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map(|p| p.now()).unwrap_or(0.0)
}
fn doc() -> web_sys::Document {
    web_sys::window().and_then(|w| w.document()).expect("document")
}
fn listen<Ev: wasm_bindgen::convert::FromWasmAbi + 'static>(el: &impl AsRef<web_sys::EventTarget>, ev: &str, f: impl Fn(Ev) + 'static) {
    let cb = Closure::<dyn Fn(Ev)>::new(f).into_js_value();
    let _ = el.as_ref().add_event_listener_with_callback(ev, cb.unchecked_ref());
}
fn parse_float(v: &str) -> f64 {
    js_sys::Number::parse_float(v)
}
fn parse_int(v: &str) -> f64 {
    js_sys::Number::parse_int(v, 10)
}
fn re(src: &str, flags: &str) -> RegExp {
    RegExp::new(src, flags)
}
fn replace(s: &str, r: &RegExp, with: &str) -> String {
    String::from(JsString::from(s).replace_by_pattern(r, with))
}
fn trim(s: &str) -> String {
    String::from(JsString::from(s).trim())
}
fn lower(s: &str) -> String {
    String::from(JsString::from(s).to_lower_case())
}
/// Zahlen einer Liste des Programms (jede Art Zahlen-Liste, exakt als f64)
fn f64s(v: &JsValue, lo: f64, hi: f64) -> Vec<f64> {
    let part = mcall(v, "subarray", &[lo.into(), hi.into()]);
    if none(&part) {
        return vec![];
    }
    Float64Array::new(&part).to_vec()
}
/// Klammern/Zeilenumbrüche aus übersetzten Texten raus (G-Code-Kommentar)
fn ascii(s: &str) -> String {
    let n = String::from(JsString::from(s).normalize("NFD"));
    let n = replace(&n, &re("[\\u0300-\\u036f]", "g"), "");
    let n = replace(&n, &re("[^\\x20-\\x7e]", "g"), "");
    trim(&replace(&n, &re("[()]", "g"), ""))
}
fn fmt_time(sec: f64) -> String {
    let sec = Math::max(0.0, Math::round(sec));
    let h = Math::floor(sec / 3600.0);
    let m = Math::floor((sec % 3600.0) / 60.0);
    let s = sec % 60.0;
    let pad = |v: f64| {
        let t = js_str(v);
        if t.chars().count() < 2 {
            format!("0{t}")
        } else {
            t
        }
    };
    if yes(h) {
        format!("{}:{}:{}", js_str(h), pad(m), pad(s))
    } else {
        format!("{}:{}", js_str(m), pad(s))
    }
}
fn warn_key(kind: &str) -> &'static str {
    match kind {
        "rapid" => "sim.warn.rapid",
        "spindleOff" => "sim.warn.spindleOff",
        "shank" => "sim.warn.shank",
        "holder" => "sim.warn.holder",
        _ => "undefined",
    }
}

/// Materialdicke ohne Angabe: Fährt der Fräser auf der tiefsten Ebene nur schmale Bahnen (Ausschneiden), ist das die
/// Unterseite – Durchschnitte bleiben offen. Räumt er dort eine Fläche aus (Tasche) oder erreicht sie nur schräg
/// (3D-Fläche), bleibt etwas Boden darunter, damit keine falschen Löcher entstehen.
fn auto_thickness(p: &JsValue, dia: f64) -> f64 {
    let n = num(p, "n");
    let cut_min_z = num(p, "cutMinZ");
    let (x0s, y0s, z0s) = (
        f64s(&get(p, "x0"), 0.0, n),
        f64s(&get(p, "y0"), 0.0, n),
        f64s(&get(p, "z0"), 0.0, n),
    );
    let (x1s, y1s, z1s) = (
        f64s(&get(p, "x1"), 0.0, n),
        f64s(&get(p, "y1"), 0.0, n),
        f64s(&get(p, "z1"), 0.0, n),
    );
    let ty = f64s(&get(p, "type"), 0.0, n);
    let mut deep = -cut_min_z;
    let mut low = 0.0;
    let (mut ln, mut x0, mut y0, mut x1, mut y1, mut flat, mut sloped) =
        (0.0, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, 0.0, 0.0);
    for i in 0..ty.len() {
        if ty[i] != MOVE_CUT {
            continue;
        }
        low = nmax(low, -z1s[i]);
        let l = Math::hypot(x1s[i] - x0s[i], y1s[i] - y0s[i]);
        if (z1s[i] - z0s[i]).abs() > 0.01 {
            sloped += l;
        } else {
            flat += l;
        }
        if (z0s[i] - cut_min_z).abs() > 0.01 || (z1s[i] - cut_min_z).abs() > 0.01 {
            continue;
        }
        ln += l;
        x0 = nmin(nmin(x0, x0s[i]), x1s[i]);
        x1 = nmax(nmax(x1, x0s[i]), x1s[i]);
        y0 = nmin(nmin(y0, y0s[i]), y1s[i]);
        y1 = nmax(nmax(y1, y0s[i]), y1s[i]);
    }
    // schräge Bahnen (senkrechte Bögen, 3D-Fläche) gehen tiefer, als die waagerechten zeigen
    if sloped >= flat {
        deep = nmax(deep, low);
    }
    // Anteil der Fläche, den die Bahnen auf der tiefsten Ebene überstreichen
    let area = (x1 - x0 + dia) * (y1 - y0 + dia);
    let through = sloped < flat && ln >= 4.0 * dia && (ln * dia) / area < 0.6;
    let t = if through { deep } else { deep + nmax(1.0, deep * 0.2) };
    nmax(1.0, Math::round(t * 100.0) / 100.0)
}

// ------------------------------------------------------------------ Zustand

struct S {
    h: Host,
    root: HtmlElement,
    view: JsValue,
    lathe: RefCell<JsValue>,
    lathe_on: Cell<bool>,
    lathe_prog: RefCell<JsValue>,
    prog: RefCell<JsValue>,
    source: RefCell<String>,
    label: RefCell<JsValue>,
    sim_time: Cell<f64>,
    playing: Cell<bool>,
    /// wurde abgespielt/gescrubbt? (sonst alles „fertig“ zeigen)
    started: Cell<bool>,
    speed: Cell<f64>,
    single: Cell<bool>,
    stop_at_halts: Cell<bool>,
    /// Haltepunkte in der Reihenfolge, in der sie gesetzt wurden (wie ein Set in JavaScript)
    breaks: RefCell<Vec<f64>>,
    halts: RefCell<JsValue>,
    feed_pct: Cell<f64>,
    live: Cell<bool>,
    last_frame: Cell<f64>,
    hi_line: Cell<f64>,
    /// nächstes geladenes Programm: Kamera nicht neu einpassen (nach „Übernehmen“)
    keep_view_once: Cell<bool>,
    load_seq: Cell<u32>,
    preparing: Cell<bool>,
    live_idx: Cell<f64>,
    live_max_line: Cell<f64>,
    live_t: Cell<f64>,
    live_at: Cell<f64>,
    live_rate: Cell<f64>,
    live_frame: Cell<f64>,
    editing: Cell<bool>,
    edit_live: Cell<bool>,
    edit_base: RefCell<Array>,
    draft: RefCell<Array>,
    undo: RefCell<Vec<Array>>,
    redo: RefCell<Vec<Array>>,
    sel_line: Cell<f64>,
    ed_row: Cell<f64>,
    ed_input: RefCell<Option<HtmlInputElement>>,
    rerendering: Cell<bool>,
    show_material: Cell<bool>,
    thick_override: Cell<f64>,
    carve_shown: Cell<f64>,
    gl_warned: Cell<bool>,
    applied_line: Cell<f64>,
    applied_prog: RefCell<JsValue>,
    carve_prog: RefCell<JsValue>,
    list_line: Cell<f64>,
    notes_logged: WeakSet,
}
type P = Rc<S>;
const SHELL: &str = r##"
    <div class="sim-layout">
      <div class="sim-main">
        <div class="sim-toolbar">
          <span class="sim-source" id="sim-source">${t("sim.noProgram")}</span>
          <span style="flex:1"></span>
          <select id="sim-example" class="sim-example" ${tip("sim.exTip")}>
            <option value="">📁 ${t("sim.exTitle")}</option>
            ${EXAMPLES}
          </select>
          <div class="sim-seg">
            <button class="sim-btn" data-view="top" ${tip("sim.viewTopTip")}>${T("sim.viewTop")}</button>
            <button class="sim-btn" data-view="iso" ${tip("sim.view3dTip")}>${T("sim.view3d")}</button>
            <button class="sim-btn" data-view="front" ${tip("sim.viewFrontTip")}>${T("sim.viewFront")}</button>
            <button class="sim-btn" id="sim-fit" ${tip("sim.fitTip")}>⛶</button>
          </div>
          <button class="sim-btn" id="sim-measure" aria-pressed="false" ${tip("sim.measureTip")}>📏 ${T("sim.measure")}</button>
          <label class="sim-check"><input type="checkbox" id="sim-rapids" checked> ${T("sim.showRapids")}</label>
          <div class="sim-seg" id="sim-mat-seg">
            <button class="sim-btn" id="sim-mat-on" ${tip("sim.materialTip")}>🪵 ${T("sim.material")}</button>
            <button class="sim-btn" id="sim-mat-off" ${tip("sim.pathsOnlyTip")}>〰 ${T("sim.pathsOnly")}</button>
          </div>
          <label class="sim-check" id="sim-machine-row" style="display:none" ${tip("sim.machineTip")}><input type="checkbox" id="sim-machine"> ${T("sim.machine")}</label>
          <label class="sim-check" id="sim-lathe-row" style="display:none" ${tip("sim.latheCutTip")}><input type="checkbox" id="sim-lathe-cut"> ${T("sim.latheCut")}</label>
          <label class="sim-check" id="sim-thick-row" ${tip("sim.thickTip")}>${T("sim.thick")}
            <input type="number" id="sim-thick" class="sim-thick" min="0.2" max="160" step="0.5"> mm</label>
        </div>
        <div class="sim-canvas-holder">
          <canvas id="sim-canvas"></canvas>
          <canvas id="sim-lathe" style="display:none;position:absolute;inset:0;width:100%;height:100%;cursor:grab;"></canvas>
          <div class="sim-measure" id="sim-measure-box" style="display:none"></div>
          <div class="sim-live" id="sim-live" style="display:none">● LIVE</div>
          <div class="sim-carve-busy" id="sim-carve-busy" style="display:none"></div>
          <div class="sim-legend sim-legend-mat" id="sim-legend-mat" style="display:none"></div>
          <div class="sim-legend" id="sim-legend-paths">
            <span><i style="background:#7ff3ff"></i><i style="background:#3b8cff"></i><i style="background:#c03ce0"></i> ${T("sim.legendCut")}</span>
            <span><i class="dash" style="border-color:#ff9a3c"></i> ${T("sim.legendRapid")}</span>
            <span><i class="dash" style="border-color:#9aa0b4"></i> ${T("sim.legendTravel")}</span>
          </div>
          <div class="sim-empty" id="sim-empty">${T("sim.emptyHint")}</div>
        </div>
        <div class="sim-controls">
          <button class="sim-btn" id="sim-start" ${tip("sim.toStartTip")}>⏮</button>
          <button class="sim-btn sim-play" id="sim-play" ${tip("sim.playTip")}>▶</button>
          <button class="sim-btn" id="sim-end" ${tip("sim.toEndTip")}>⏭</button>
          <select id="sim-speed" ${tip("sim.speedTip")}>
            ${SPEEDS}
          </select>
          <input type="range" id="sim-slider" min="0" max="1000" step="1" value="0">
          <span class="sim-time" id="sim-time">0:00 / 0:00</span>
        </div>
        <div class="sim-controls sim-controls2">
          <button class="sim-btn" id="sim-prev" ${tip("sim.prevTip")}>◂|</button>
          <button class="sim-btn" id="sim-next" ${tip("sim.nextTip")}>|▸</button>
          <label class="sim-check" ${tip("sim.singleTip")}><input type="checkbox" id="sim-single"> ${T("sim.single")}</label>
          <label class="sim-check" ${tip("sim.haltTip")}><input type="checkbox" id="sim-halt" checked> ${T("sim.halt")}</label>
          <label class="sim-check sim-feed" ${tip("sim.feedTip")}>${T("sim.feed")} <input type="range" id="sim-feed" min="10" max="200" step="5" value="100"> <b id="sim-feed-val">100 %</b></label>
          <span class="sim-stop-msg" id="sim-stop-msg"></span>
        </div>
      </div>

      <aside class="sim-side">
        <div class="sim-box">
          <h4>${T("sim.info")}</h4>
          <div class="sim-info" id="sim-info"></div>
        </div>
        <div class="sim-box sim-warn-box" id="sim-note-box" style="display:none">
          <h4>⚠ <span id="sim-note-title"></span> <span id="sim-note-n"></span></h4>
          <div class="sim-warn-list" id="sim-note-list"></div>
        </div>
        <div class="sim-box sim-warn-box" id="sim-warn-box" style="display:none">
          <h4>⚠ ${T("sim.warnTitle")} <span id="sim-warn-n"></span></h4>
          <div class="sim-warn-list" id="sim-warn-list"></div>
        </div>
        <div class="sim-box">
          <h4>${T("sim.job")}</h4>
          <button id="sim-to-job" class="btn-secondary" ${tip("sim.toJobTip")}>📥 ${T("sim.toJob")}</button>
          <div class="sim-job-row">
            <button id="sim-job-start" class="btn-primary">▶ ${T("rp.start")}</button>
            <button id="sim-job-pause" class="btn-secondary">⏸ ${T("rp.pause")}</button>
            <button id="sim-job-stop" class="btn-secondary sim-stop" ${tip("rp.stopTip")}>⏹ ${T("rp.stop")}</button>
          </div>
          <button id="sim-job-resume" class="btn-secondary not-lathe" ${tip("res.simTip")}>⏭ ${T("res.simBtn")}</button>
          <div class="sim-job-state" id="sim-job-state"></div>
        </div>
        <div class="sim-box sim-code-box">
          <h4>${T("sim.code")} <span id="sim-line-info"></span>
            <button class="sim-btn sim-ed-toggle" id="sim-ref" ${tip("gref.btnTip")}>📚</button>
            <button class="sim-btn sim-ed-toggle" id="sim-ed-toggle" ${tip("sim.ed.editTip")}>✏️ ${T("sim.ed.edit")}</button></h4>
          <div class="sim-ed-bar" id="sim-ed-bar" style="display:none">
            <button class="sim-btn" id="sim-ed-undo" ${tip("sim.ed.undoTip")}>↶</button>
            <button class="sim-btn" id="sim-ed-redo" ${tip("sim.ed.redoTip")}>↷</button>
            <button class="sim-btn" id="sim-ed-change" ${tip("sim.ed.changeTip")}>✎</button>
            <button class="sim-btn" id="sim-ed-del" ${tip("sim.ed.delTip")}>🗑</button>
            <select id="sim-ed-ins" ${tip("sim.ed.insTip")}>
              <option value="">＋ ${t("sim.ed.insert")}</option>
              <option value="blank">${t("sim.ed.insBlank")}</option>
              <option value="M0">M0 – ${t("sim.ed.insPause")}</option>
              <option value="F">F… – ${t("sim.ed.insFeed")}</option>
              <option value="G4">G4 P1 – ${t("sim.ed.insDwell")}</option>
              <optgroup label="${t("sim.snTitle")}">
                ${SNIPPETS}
              </optgroup>
            </select>
            <span style="flex:1"></span>
            <button class="btn-primary" id="sim-ed-apply">✓ ${T("sim.ed.apply")}</button>
            <button class="btn-secondary" id="sim-ed-cancel" ${tip("sim.ed.cancelTip")}>✕</button>
          </div>
          <div class="sim-ed-note" id="sim-ed-note" style="display:none">
            <div id="sim-ed-hint"></div>
            <div id="sim-ed-msg" class="sim-warn"></div>
            <div id="sim-ed-ov" class="sim-ed-ov">
              <div>${T("sim.ed.ovHint")}</div>
              <div class="sim-ed-ov-row"><b>${T("sim.ed.ovFeed")}</b>
                <button class="sim-btn" data-ov="feed:-10">−10%</button><button class="sim-btn" data-ov="feed:100">100%</button><button class="sim-btn" data-ov="feed:10">+10%</button>
                <i id="sim-ed-ovf"></i></div>
              <div class="sim-ed-ov-row"><b>${T("sim.ed.ovSpindle")}</b>
                <button class="sim-btn" data-ov="spindle:-10">−10%</button><button class="sim-btn" data-ov="spindle:100">100%</button><button class="sim-btn" data-ov="spindle:10">+10%</button>
                <i id="sim-ed-ovs"></i></div>
            </div>
          </div>
          <div class="sim-code" id="sim-code"><div id="sim-code-inner"></div></div>
        </div>
      </aside>
    </div>"##;

impl S {
    // -------------------------------------------------- kleine Helfer

    fn el(&self, id: &str) -> HtmlElement {
        self.root
            .query_selector(&format!("#{id}"))
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
            .unwrap_or_else(|| panic!("sim: #{id} missing"))
    }
    fn display(&self, id: &str, v: &str) {
        let _ = self.el(id).style().set_property("display", v);
    }
    fn text(&self, id: &str, v: &str) {
        self.el(id).set_text_content(Some(v));
    }
    fn toggle(&self, id: &str, cls: &str, on: bool) {
        let _ = self.el(id).class_list().toggle_with_force(cls, on);
    }
    fn disable(&self, id: &str, on: bool) {
        let _ = Reflect::set(&self.el(id), &"disabled".into(), &on.into());
    }
    fn t(&self, k: &str) -> String {
        self.h.t(k)
    }
    fn tv(&self, k: &str, vars: &[(&str, JsValue)]) -> String {
        self.h.tv(k, vars)
    }
    fn log(&self, s: &str) {
        self.h.log(s);
    }
    fn vcall(&self, k: &str, args: &[JsValue]) -> JsValue {
        mcall(&self.view, k, args)
    }
    fn vset(&self, k: &str, v: &JsValue) {
        let _ = Reflect::set(&self.view, &k.into(), v);
    }
    fn prog(&self) -> Option<JsValue> {
        let p = self.prog.borrow().clone();
        (!none(&p)).then_some(p)
    }
    fn total(&self) -> f64 {
        self.prog().map(|p| num(&p, "totalTime")).unwrap_or(0.0)
    }
    fn stream(&self) -> JsValue {
        self.h.call("stream", &[])
    }
    fn running(&self) -> bool {
        get(&self.stream(), "isRunning").is_truthy()
    }
    fn on_machine(&self) -> bool {
        get(&self.stream(), "onMachine").is_truthy()
    }
    fn mstatus(&self) -> JsValue {
        get(&self.h.call("machine", &[]), "status")
    }
    fn machine_runs(&self) -> bool {
        get(&self.mstatus(), "state").as_string().as_deref() == Some("Run")
    }
    fn is(&self, what: &str) -> bool {
        self.h.call(what, &[]).is_truthy()
    }
    fn source_is(&self, s: &str) -> bool {
        *self.source.borrow() == s
    }
    /// positionAt(prog, t) → (Ergebnis, i)
    fn pos(&self, p: &JsValue, t: f64) -> (JsValue, f64) {
        let r = self.h.call("positionAt", &[p.clone(), t.into()]);
        let i = num(&r, "i");
        (r, i)
    }
    fn time_before_line(&self, p: &JsValue, line: f64) -> f64 {
        self.h
            .call("timeBeforeLine", &[p.clone(), line.into()])
            .as_f64()
            .unwrap_or(f64::NAN)
    }
    fn first_move_of_line(&self, p: &JsValue, line: f64) -> f64 {
        self.h
            .call("firstMoveOfLine", &[p.clone(), line.into()])
            .as_f64()
            .unwrap_or(f64::NAN)
    }
    /// dauert etwas länger als 30 ms: beim Entwickeln ins Terminal (devTiming.ts)
    fn slow(self: &P, label: &str, f: impl FnOnce(&P) + 'static) {
        let s = self.clone();
        let cb = Closure::once_into_js(move || f(&s));
        self.h.call("slow", &[label.into(), cb]);
    }
    fn dev_note(&self, text: &str) {
        self.h.call("devNote", &[text.into()]);
    }

    // -------------------------------------------------- Programm

    /// G-Code einlesen (Drehachse: wickeln macht der Aufrufer); sofort gelesen: ein Lesen im Hintergrund ist damit überholt
    fn parse_sim(&self, lines: &JsValue, src: &str) -> JsValue {
        self.load_seq.set(self.load_seq.get().wrapping_add(1));
        self.preparing.set(false);
        self.h.call("parse", &[lines.clone(), src.into()])
    }

    /// Neues Programm anzeigen. Große Programme werden im Hintergrund gelesen: bis dahin gibt es kein Programm und die
    /// Anzeige sagt „wird vorbereitet“
    fn set_program(self: &P, lines: JsValue, name: JsValue, src: String) {
        if len(&lines) < num(&self.h.0, "workerMin") {
            let p = self.parse_sim(&lines, &src);
            self.show_program(p, name, src);
            return;
        }
        let seq = self.load_seq.get().wrapping_add(1);
        self.load_seq.set(seq);
        self.preparing.set(true);
        *self.prog.borrow_mut() = JsValue::NULL;
        *self.source.borrow_mut() = src.clone();
        *self.label.borrow_mut() = name.clone();
        self.playing.set(false);
        self.started.set(false);
        self.live.set(false);
        self.vset("live", &false.into());
        self.hi_line.set(-1.0);
        if !self.keep_view_once.get() {
            self.vcall("setProgram", &[JsValue::NULL]);
        }
        self.rebuild_carve(false, "program prepared");
        self.update_info();
        self.update_ui();
        self.update_job_state();
        self.update_edit_ui();
        self.render_code_list();
        let s = self.clone();
        let pr = self.h.call("parseAsync", &[lines]);
        spawn_local(async move {
            let Ok(pr) = pr.dyn_into::<Promise>() else { return };
            let Ok(p) = JsFuture::from(pr).await else { return };
            if seq != s.load_seq.get() {
                return; // inzwischen etwas anderes geladen
            }
            s.preparing.set(false);
            let p = s.h.call("finish", &[p, src.as_str().into()]);
            s.show_program(p, name, src);
        });
    }

    fn show_program(self: &P, p: JsValue, name: JsValue, src: String) {
        let b = self.h.call("bed", &[]);
        self.vcall("setBed", &[get(&b, "w"), get(&b, "h")]);
        self.slow("sim zones", |s| {
            let z = s.h.call("zones", &[]);
            s.vcall("setZones", &[z]);
        });
        *self.prog.borrow_mut() = p.clone();
        self.slow("sim stops", move |s| s.new_stops(&p));
        *self.source.borrow_mut() = src;
        *self.label.borrow_mut() = name;
        self.sim_time.set(0.0);
        self.playing.set(false);
        self.started.set(false);
        self.live.set(false);
        self.vset("live", &false.into());
        self.hi_line.set(-1.0);
        self.live_idx.set(0.0);
        self.live_at.set(0.0);
        self.vcall("setHighlight", &[(-1.0).into()]);
        self.thick_override.set(0.0);
        self.slow("sim carve start", |s| s.rebuild_carve(false, "program shown"));
        self.slow("sim paths", |s| {
            let p = s.prog.borrow().clone();
            if s.keep_view_once.get() {
                s.vcall("replaceProgram", &[p]);
            } else {
                s.vcall("setProgram", &[p]);
            }
        });
        self.keep_view_once.set(false);
        self.vcall("setProgress", &[(-1.0).into(), 0.into(), 0.into(), 0.into(), 0.into()]);
        self.slow("sim info", |s| {
            s.update_info();
            s.update_ui();
            s.update_job_state();
            s.update_edit_ui();
        });
        self.slow("sim code list", |s| s.render_code_list());
    }

    /// Warum steht die Simulation? (leer = läuft oder frei gewählt)
    fn show_stop(self: &P, stop: &JsValue) {
        let why = get(stop, "why").as_string().unwrap_or_default();
        let real = !none(stop) && why != "single";
        let line = num(stop, "line");
        let msg = if real {
            self.tv(&format!("sim.stop.{why}"), &[("n", (line + 1.0).into())])
        } else {
            String::new()
        };
        self.text("sim-stop-msg", &msg);
        if real {
            self.scroll_code_to(line, true);
        }
    }

    fn update_feed(&self) {
        let f = self.feed_pct.get();
        let mut s = format!("{} %", js_str(f));
        if let Some(p) = self.prog() {
            if f != 100.0 {
                let t = self.h.call("scaledTime", &[p, (f / 100.0).into()]).as_f64().unwrap_or(f64::NAN);
                s += &format!(" → {}", fmt_time(t));
            }
        }
        self.text("sim-feed-val", &s);
    }

    /// Neues Programm: alte Haltepunkte gehören nicht dazu
    fn new_stops(self: &P, p: &JsValue) {
        self.breaks.borrow_mut().clear();
        let h = self.h.call("haltsOf", &[get(p, "lines")]);
        *self.halts.borrow_mut() = h;
        self.show_stop(&JsValue::NULL);
        self.update_feed();
    }

    /// Zeitpunkt kurz vor dem Ende einer Bewegung (so bleibt ihre Zeile die aktuelle)
    fn move_end(&self, i: f64) -> f64 {
        let Some(p) = self.prog() else { return 0.0 };
        let t0 = ix(&get(&p, "t0"), i);
        Math::max(t0, t0 + ix(&get(&p, "dur"), i) - 1e-6)
    }

    fn toggle_play(self: &P) {
        let Some(p) = self.prog() else { return };
        if self.live.get() {
            return;
        }
        if !self.playing.get() && self.sim_time.get() >= num(&p, "totalTime") - 1e-6 {
            self.sim_time.set(0.0);
        }
        self.show_stop(&JsValue::NULL);
        self.playing.set(!self.playing.get());
        self.started.set(true);
        self.last_frame.set(now());
        self.apply_time(false, false);
    }

    fn seek(self: &P, time: f64) {
        let Some(p) = self.prog() else { return };
        self.show_stop(&JsValue::NULL);
        self.started.set(true);
        self.sim_time.set(Math::max(0.0, Math::min(num(&p, "totalTime"), time)));
        self.apply_time(true, false);
    }

    /// Nächster Durchlauf: flüssig, solange die Simulation sichtbar ist, sonst nur selten nachsehen
    fn next_tick(self: &P) {
        let active = doc()
            .get_element_by_id("tab-sim")
            .map(|t| t.class_list().contains("active"))
            .unwrap_or(false);
        let s = self.clone();
        let Some(w) = web_sys::window() else { return };
        if active {
            let cb = Closure::once_into_js(move |t: f64| s.tick(t));
            let _ = w.request_animation_frame(cb.unchecked_ref());
        } else {
            let cb = Closure::once_into_js(move || s.tick(now()));
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 250);
        }
    }

    fn tick(self: &P, now: f64) {
        self.update_carve_ui(false);
        let lathe = self.lathe.borrow().clone();
        if !none(&lathe) {
            let on = self.lathe_on.get() && (self.playing.get() || (self.live.get() && self.machine_runs()));
            mcall(&lathe, "turn", &[now.into(), on.into()]);
        }
        let prog = self.prog();
        if let (true, Some(p)) = (self.playing.get(), prog.clone()) {
            let dt = Math::min(0.1, (now - self.last_frame.get()) / 1000.0);
            let (_, at) = self.pos(&p, self.sim_time.get());
            let rapid = at >= 0.0 && ix(&get(&p, "type"), at) == MOVE_RAPID;
            let f = if at >= 0.0 && !rapid { self.feed_pct.get() / 100.0 } else { 1.0 };
            let to = self.sim_time.get() + dt * self.speed.get() * f;
            let halts = self.halts.borrow().clone();
            let use_halts = self.stop_at_halts.get() && len(&halts) > 0.0;
            let stop = if self.single.get() || !self.breaks.borrow().is_empty() || use_halts {
                let set = js_sys::Set::new(&JsValue::UNDEFINED);
                for b in self.breaks.borrow().iter() {
                    set.add(&(*b).into());
                }
                let rules = obj(&[
                    ("single", self.single.get().into()),
                    ("breaks", set.into()),
                    ("halts", if self.stop_at_halts.get() { halts } else { Array::new().into() }),
                ]);
                self.h.call("nextStop", &[p.clone(), self.sim_time.get().into(), to.into(), rules])
            } else {
                JsValue::NULL
            };
            let has_stop = !none(&stop);
            self.sim_time.set(if has_stop { num(&stop, "time") } else { to });
            if has_stop {
                self.playing.set(false);
                self.show_stop(&stop);
            }
            let total = num(&p, "totalTime");
            if self.sim_time.get() >= total {
                self.sim_time.set(total);
                self.playing.set(false);
            }
            self.apply_time(true, true);
        } else if let (true, Some(p)) = (self.live.get(), prog) {
            if yes(self.live_at.get()) && self.on_machine() && now - self.live_frame.get() >= self.live_frame_gap() {
                // Ziel = letzte Messung + gemessenes Tempo seit der Messung (höchstens 1 s voraus, nie über die Puffer-Grenze)
                let lf = self.live_frame.get();
                let dt = Math::min(0.25, (now - if yes(lf) { lf } else { now }) / 1000.0);
                self.live_frame.set(now);
                let run = self.machine_runs();
                let ahead = if run {
                    Math::min(1.0, ((now - self.live_at.get()) / 1000.0) * self.live_rate.get())
                } else {
                    0.0
                };
                let target = Math::min(self.live_t.get() + ahead, self.time_before_line(&p, self.live_max_line.get()));
                let diff = target - self.sim_time.get();
                if diff.abs() > 2.0 {
                    self.sim_time.set(target); // großer Sprung (Start, Fortsetzen): sofort
                } else if diff.abs() > 1e-4 {
                    self.sim_time.set(self.sim_time.get() + diff * (1.0 - Math::exp(-dt / LIVE_EASE)));
                } else {
                    self.next_tick();
                    self.last_frame.set(now);
                    return; // steht: nichts neu zeichnen
                }
                self.apply_time(!self.editing.get(), true);
            }
        }
        self.last_frame.set(now);
        self.next_tick();
    }

    /// Abstand zwischen zwei Live-Bildern: so oft wie möglich, bei großen Programmen (langsames Zeichnen) seltener
    fn live_frame_gap(&self) -> f64 {
        Math::max(0.0, Math::min(200.0, num(&self.view, "drawMs") * 2.0 - 16.0))
    }

    fn apply_time(self: &P, scroll_list: bool, from_tick: bool) {
        let Some(p) = self.prog() else { return };
        if !self.started.get() {
            self.vcall("setProgress", &[(-1.0).into(), 0.into(), 0.into(), 0.into(), 0.into()]);
            self.sync_lathe(-1.0, 0.0);
            self.update_ui();
            return;
        }
        let (r, i) = self.pos(&p, self.sim_time.get());
        self.vcall(
            "setProgress",
            &[get(&r, "i"), get(&r, "frac"), get(&r, "x"), get(&r, "y"), get(&r, "z")],
        );
        self.sync_lathe(i, num(&r, "frac"));
        self.update_ui();
        // Liste nur neu bauen, wenn sich die Zeile ändert (Abspielen/Live laufen mit voller Bildrate)
        let line = if i >= 0.0 { ix(&get(&p, "line"), i) } else { 0.0 };
        if from_tick && line == self.applied_line.get() && p == *self.applied_prog.borrow() {
            return;
        }
        self.applied_line.set(line);
        *self.applied_prog.borrow_mut() = p;
        if scroll_list {
            self.scroll_code_to(line, false);
        } else {
            self.render_code_list();
        }
    }

    /// Werkzeug auf die gemeldete Maschinen-Position setzen: erste Bahn ab live_idx (bis zur Puffer-Grenze), die durch die
    /// Position geht. Passt nichts (z. B. andere Einheit/Versatz), wie früher die Puffer-Grenze zeigen.
    fn follow_machine(self: &P) {
        let Some(p) = self.prog() else { return };
        let wpos = get(&self.mstatus(), "wpos");
        let (x, y, z) = (ix(&wpos, 0.0), ix(&wpos, 1.0), ix(&wpos, 2.0));
        let hi = Math::min(num(&p, "n"), self.first_move_of_line(&p, self.live_max_line.get()) + 1.0);
        let lo = Math::max(self.live_idx.get(), hi - 20000.0);
        let (mut best, mut best_u) = (-1.0, 0.0);
        let tol2 = LIVE_TOL * LIVE_TOL;
        if lo < hi {
            let a = |k: &str| f64s(&get(&p, k), lo, hi);
            let (x0, y0, z0, x1, y1, z1) = (a("x0"), a("y0"), a("z0"), a("x1"), a("y1"), a("z1"));
            for k in 0..x0.len().min(x1.len()) {
                let (ax, ay, az) = (x0[k], y0[k], z0[k]);
                let (dx, dy, dz) = (x1[k] - ax, y1[k] - ay, z1[k] - az);
                let l2 = dx * dx + dy * dy + dz * dz;
                let u = if l2 > 1e-12 {
                    nmax(0.0, nmin(1.0, ((x - ax) * dx + (y - ay) * dy + (z - az) * dz) / l2))
                } else {
                    0.0
                };
                let (ex, ey, ez) = (ax + u * dx - x, ay + u * dy - y, az + u * dz - z);
                if ex * ex + ey * ey + ez * ez <= tol2 {
                    best = lo + k as f64;
                    best_u = u;
                    break;
                }
            }
        }
        let now = now();
        if best >= 0.0 {
            let t = ix(&get(&p, "t0"), best) + best_u * ix(&get(&p, "dur"), best);
            // Tempo aus zwei Messungen (geglättet); Stillstand (Halt, Werkzeugwechsel) zählt nicht
            let dt_real = (now - self.live_at.get()) / 1000.0;
            if yes(self.live_at.get()) && self.machine_runs() && dt_real > 0.05 && dt_real < 2.0 && t >= self.live_t.get() {
                let r = Math::max(
                    0.05,
                    Math::min(3.0, 0.6 * self.live_rate.get() + 0.4 * ((t - self.live_t.get()) / dt_real)),
                );
                self.live_rate.set(r);
            }
            let first = !yes(self.live_at.get());
            self.live_idx.set(best);
            self.live_t.set(t);
            self.live_at.set(now);
            if first {
                self.sim_time.set(t);
                self.apply_time(!self.editing.get(), false);
            }
            // sonst gleitet tick() dorthin
        } else if !yes(self.live_at.get()) {
            self.sim_time.set(self.time_before_line(&p, self.live_max_line.get()));
            self.apply_time(!self.editing.get(), false);
        }
    }

    fn update_ui(&self) {
        let prog = self.prog();
        let has = prog.as_ref().map(|p| num(p, "n") > 0.0).unwrap_or(false);
        let live = self.live.get();
        self.display("sim-empty", if has { "none" } else { "flex" });
        self.display("sim-live", if live { "block" } else { "none" });
        self.text("sim-play", if self.playing.get() { "⏸" } else { "▶" });
        let total = self.total();
        self.text("sim-time", &format!("{} / {}", fmt_time(self.sim_time.get()), fmt_time(total)));
        let slider: HtmlInputElement = self.el("sim-slider").unchecked_into();
        let v = if total > 0.0 {
            Math::round((self.sim_time.get() / total) * 1000.0)
        } else {
            0.0
        };
        slider.set_value(&js_str(v));
        slider.set_disabled(!has || live);
        self.disable("sim-play", !has || live);
        let src = match prog {
            Some(_) => {
                let k = match self.source.borrow().as_str() {
                    "job" => "sim.sourceJob",
                    "example" => "sim.sourceExample",
                    _ => "sim.sourceDesign",
                };
                format!("{}: {}", self.t(k), jstr(&self.label.borrow()))
            }
            None => self.t("sim.noProgram"),
        };
        self.text("sim-source", &src);
        let info = match &prog {
            Some(p) if self.started.get() => {
                let (_, i) = self.pos(p, self.sim_time.get());
                if i >= 0.0 {
                    self.tv(
                        "sim.lineOf",
                        &[
                            ("n", (ix(&get(p, "line"), i) + 1.0).into()),
                            ("total", len(&get(p, "lines")).into()),
                        ],
                    )
                } else {
                    String::new()
                }
            }
            Some(p) => self.tv("sim.lines", &[("n", len(&get(p, "lines")).into())]),
            None => String::new(),
        };
        self.text("sim-line-info", &info);
    }

    /// Was an diesem Programm auffällt: nicht nachgebildete Befehle (simNotes.ts)
    fn note_text(&self, n: &JsValue) -> String {
        let kind = jstr(&get(n, "kind"));
        let count = num(n, "count");
        let mut s = self.tv(&format!("sim.note.{kind}"), &[("c", get(n, "code"))]);
        if count > 1.0 {
            s += &format!(" ({}×)", js_str(count));
        }
        s
    }
    fn update_notes(&self) {
        let prog = self.prog();
        let notes = prog.as_ref().map(|p| arr(&get(p, "notes"))).unwrap_or_default();
        let st = self.stream();
        let issues = match &prog {
            Some(p) if self.source_is("job") && get(p, "lines") == get(&st, "loadedLines") => arr(&get(&st, "fileIssues")),
            _ => vec![],
        };
        let total = notes.len() + issues.len();
        self.display("sim-note-box", if total > 0 { "flex" } else { "none" });
        let Some(p) = prog else { return };
        if total == 0 {
            return;
        }
        self.text(
            "sim-note-title",
            &self.t(if notes.is_empty() { "sim.fileTitle" } else { "sim.noteTitle" }),
        );
        self.text("sim-note-n", &total.to_string());
        // Nur Befehlsnamen und feste Texte, trotzdem esc(): der G-Code kommt aus fremden Dateien
        let mut html = String::new();
        for n in &notes {
            let line = num(n, "line");
            html += &format!(
                "<div class=\"sim-warn-row\" data-wline=\"{}\"><b>{}</b> {}</div>",
                js_str(line),
                self.tv("sim.warnLine", &[("n", (line + 1.0).into())]),
                esc(&self.note_text(n))
            );
        }
        for i in issues.iter().take(50) {
            let line = num(i, "line");
            html += &format!(
                "<div class=\"sim-warn-row\" data-wline=\"{}\"><b>{}</b> {}</div>",
                js_str(line - 1.0),
                self.tv("sim.warnLine", &[("n", line.into())]),
                esc(&self.t(&format!("fcheck.{}", jstr(&get(i, "rule")))))
            );
        }
        if issues.len() > 50 {
            html += &format!("<div class=\"sim-muted\">… +{}</div>", issues.len() - 50);
        }
        self.el("sim-note-list").set_inner_html(&html);
        // einmal je Programm auch in die Konsole: den Reiter sieht nicht jeder an
        let lines = get(&p, "lines");
        if !notes.is_empty() && self.source_is("job") && lines.is_object() && !self.notes_logged.has(lines.unchecked_ref()) {
            self.notes_logged.add(lines.unchecked_ref());
            let msg = self.tv(
                "sim.noteLog",
                &[
                    ("n", (notes.len() as f64).into()),
                    ("line", (num(&notes[0], "line") + 1.0).into()),
                    ("text", self.note_text(&notes[0]).into()),
                ],
            );
            self.log(&msg);
        }
    }

    fn update_info(&self) {
        self.update_notes();
        let el = self.el("sim-info");
        let Some(p) = self.prog() else {
            let k = if self.preparing.get() { "sim.preparing" } else { "sim.noProgram" };
            el.set_inner_html(&format!("<div class=\"sim-muted\">{}</div>", self.t(k)));
            return;
        };
        // Drehachse: Maße vor dem Wickeln (wie im G-Code), dazu Durchmesser und Drehbereich
        let rot = get(&p, "rotary");
        let has_rot = rot.is_truthy();
        let b = if has_rot { get(&rot, "flat") } else { get(&p, "bounds") };
        let row = |k: &str, v: &str| format!("<div><span>{k}</span><b>{v}</b></div>");
        let len_s = |v: f64, d: f64| jstr(&self.h.call("fmtLen", &[v.into(), d.into()]));
        let long = |v: f64| jstr(&self.h.call("fmtLong", &[v.into()]));
        let unit = jstr(&self.h.call("unitName", &[]));
        let motion = jstr(&self.h.call("motionSource", &[]));
        let mut html = row(&self.t("sim.estTime"), &fmt_time(num(&p, "totalTime")));
        html += &row(&self.t("sim.timeBasis"), &self.t(&format!("sim.timeBasis.{motion}")));
        html += &row(&self.t("sim.cutLength"), &long(num(&p, "cutLength")));
        html += &row(&self.t("sim.rapidLength"), &long(num(&p, "rapidLength")));
        html += &row(
            "X",
            &format!("{} … {} {unit}", len_s(num(&b, "minX"), 1.0), len_s(num(&b, "maxX"), 1.0)),
        );
        html += &row(
            "Y",
            &format!("{} … {} {unit}", len_s(num(&b, "minY"), 1.0), len_s(num(&b, "maxY"), 1.0)),
        );
        html += &row(
            "Z",
            &format!("{} … {} {unit}", len_s(num(&b, "minZ"), 2.0), len_s(num(&b, "maxZ"), 2.0)),
        );
        if has_rot {
            let shape = jstr(&get(&get(&rot, "stock"), "shape"));
            let d = if shape == "round" {
                format!("Ø {}", jstr(&self.h.call("fmtLenU", &[(num(&rot, "R") * 2.0).into(), 1.into()])))
            } else {
                self.t(&format!("rot.shape.{shape}"))
            };
            let info = self.tv(
                "sim.rotaryInfo",
                &[
                    ("a0", Math::round(num(&rot, "aMin")).into()),
                    ("a1", Math::round(num(&rot, "aMax")).into()),
                ],
            );
            html += &row("⟳", &format!("{d} · {info}"));
        }
        html += &row(&self.t("sim.moves"), &jstr(&get(&p, "n")));
        html += &format!("<div class=\"sim-muted\">{}</div>", self.t("sim.estNote"));
        let bed = self.h.call("bed", &[]);
        // Drehen: X ist der Radius und Z läuft ins Minus – das Bett der Zeichnung sagt dazu nichts
        if yes(num(&p, "n"))
            && !has_rot
            && !self.is("isLathe")
            && (num(&b, "minX") < -0.01
                || num(&b, "minY") < -0.01
                || num(&b, "maxX") > num(&bed, "w") + 0.01
                || num(&b, "maxY") > num(&bed, "h") + 0.01)
        {
            html += &format!("<div class=\"sim-warn\">⚠ {}</div>", self.t("sim.outOfBed"));
        }
        el.set_inner_html(&html);
    }

    fn update_job_state(&self) {
        self.display("sim-to-job", if self.source_is("design") { "block" } else { "none" });
        let st = self.stream();
        let run = get(&st, "isRunning").is_truthy();
        // Beispiel: der geladene Job ist ein anderer als das Bild – von hier aus nicht starten (Stopp bleibt immer)
        for id in ["sim-job-start", "sim-job-resume"] {
            self.disable(id, self.source_is("example") && !run);
        }
        let total = get(&st, "totalLines");
        let mut s = if run {
            let k = if get(&st, "isPaused").is_truthy() {
                "sim.jobPaused"
            } else {
                "sim.jobRunning"
            };
            format!("{} – {}/{}", self.t(k), jstr(&get(&st, "currentLine")), jstr(&total))
        } else if total.is_truthy() {
            self.tv("sim.jobReady", &[("n", total)])
        } else {
            self.t("sim.jobNone")
        };
        if self.source_is("example") && !run {
            s = self.t("sim.exOnly");
        }
        self.text("sim-job-state", &s);
    }

    // -------------------------------------------------- Material

    fn rebuild_lathe(&self) {
        let cv = self.el("sim-lathe");
        self.lathe_on.set(false);
        let prog = self.prog();
        let fits = prog.as_ref().map(|p| yes(num(p, "n")) && num(p, "n") <= LATHE_MAX).unwrap_or(false);
        if self.is("isLathe") && fits {
            let p = prog.unwrap();
            if none(&self.lathe.borrow()) {
                let l = self.h.call("newLathe", &[cv.into()]);
                *self.lathe.borrow_mut() = l;
            }
            let lathe = self.lathe.borrow().clone();
            if get(&lathe, "ok").is_truthy() {
                let same = *self.lathe_prog.borrow() == p;
                *self.lathe_prog.borrow_mut() = p.clone();
                let scene = self.h.call("latheScene", &[p.clone()]);
                mcall(&lathe, "setScene", &[scene, same.into()]);
                self.lathe_on.set(true);
                if self.started.get() {
                    let (r, i) = self.pos(&p, self.sim_time.get());
                    mcall(&lathe, "setProgress", &[i.into(), get(&r, "frac")]);
                } else {
                    mcall(&lathe, "setProgress", &[(-1.0).into(), 0.into()]);
                }
            }
        } else {
            let lathe = self.lathe.borrow().clone();
            if !none(&lathe) {
                mcall(&lathe, "setScene", &[JsValue::NULL]);
                *self.lathe_prog.borrow_mut() = JsValue::NULL;
            }
        }
        self.show_lathe();
    }
    fn show_lathe(&self) {
        let on = self.lathe_on.get() && self.show_material.get();
        self.display("sim-lathe", if on { "block" } else { "none" });
        self.display("sim-lathe-row", if on { "" } else { "none" });
        self.display("sim-measure", if on { "none" } else { "" });
    }
    fn sync_lathe(&self, i: f64, frac: f64) {
        if self.lathe_on.get() && self.show_material.get() {
            let lathe = self.lathe.borrow().clone();
            if !none(&lathe) {
                let i = if i < 0.0 && self.live.get() { 0.0 } else { i };
                mcall(&lathe, "setProgress", &[i.into(), frac.into()]);
            }
        }
    }
    /// Läuft gerade ein Job an der echten Maschine (und die Simulation zeigt ihn)?
    fn job_on_machine(&self) -> bool {
        self.live.get() && self.on_machine()
    }

    /// Materialabtrag für das aktuelle Programm neu aufsetzen (Fräse, Laser, Plasma – auch um die Drehachse)
    fn rebuild_carve(&self, sync: bool, why: &str) {
        // Während eines Jobs an der Maschine: nur neu aufbauen, wenn sich das Programm geändert hat. Andere Anlässe (Rohteil,
        // Plasma-/Laser-Einstellungen …) ändern den laufenden Job nicht – ein Neuaufbau hieße alles von vorn rechnen
        let prog = self.prog.borrow().clone();
        if self.job_on_machine() && get(&self.view, "material").is_truthy() && *self.carve_prog.borrow() == prog {
            self.dev_note(&format!("simulation: rebuild skipped during a job – {why}"));
            return;
        }
        if self.live.get() {
            self.dev_note(&format!("simulation: material rebuilt during a job – {why}"));
        }
        *self.carve_prog.borrow_mut() = prog.clone();
        let mut c = JsValue::NULL;
        let lathe = self.is("isLathe"); // Drehen hat seine eigene 3D-Ansicht
        self.rebuild_lathe();
        let kind = if self.is("isLaser") {
            "laser"
        } else if self.is("isPlasma") {
            "plasma"
        } else {
            "mill"
        };
        if !none(&prog) && !lathe {
            let p = prog.clone();
            let st = self.h.call("stock", &[]);
            let thick = num(&st, "thick");
            let rot = get(&p, "rotary");
            let mut tools: JsValue = Array::new().into();
            let auto: f64;
            if kind == "mill" {
                tools = self.h.call("carveTools", &[get(&p, "lines")]);
                let mut a = if rot.is_truthy() {
                    num(&rot, "R")
                } else {
                    let dia = arr(&tools).iter().fold(0.1, |m, x| {
                        let d = get(x, "diameter");
                        nmax(m, if d.is_truthy() { d.as_f64().unwrap_or(f64::NAN) } else { 3.0 })
                    });
                    auto_thickness(&p, dia)
                };
                // Zweiseitig fräsen: die Dicke des Rohteils ist bekannt (gezeigt wird die Seite auf einem frischen Rohteil)
                let two = if rot.is_truthy() {
                    JsValue::NULL
                } else {
                    self.h.call("setup", &[])
                };
                if two.is_truthy() {
                    a = num(&two, "thickness");
                } else if !rot.is_truthy() && thick > 0.0 {
                    a = thick; // Rohteil-Dicke eingetragen: genau die zeigen
                } else if !rot.is_truthy() {
                    // Zwiebelhaut: das Programm nennt die Materialdicke, von der aus die Haut zählt
                    let sk = self.h.call("skin", &[get(&p, "lines")]);
                    if sk.is_truthy() {
                        a = nmax(a, num(&sk, "stock"));
                    }
                }
                auto = a;
            } else {
                let other = self.h.call(if kind == "laser" { "layerThick" } else { "cutThick" }, &[]);
                let fallback = if kind == "laser" { 3.0 } else { 2.0 };
                auto = if yes(thick) {
                    thick
                } else if other.is_truthy() {
                    other.as_f64().unwrap_or(f64::NAN)
                } else {
                    fallback
                };
            }
            let kerf = self.h.call("kerf", &[]);
            let o = obj(&[
                ("kind", kind.into()),
                ("tools", tools),
                (
                    "thickness",
                    (if yes(self.thick_override.get()) {
                        self.thick_override.get()
                    } else {
                        auto
                    })
                    .into(),
                ),
                (
                    "stock",
                    obj(&[
                        ("x", get(&st, "x")),
                        ("y", get(&st, "y")),
                        ("w", get(&st, "w")),
                        ("h", get(&st, "h")),
                    ]),
                ),
                ("sMax", self.h.call("sMax", &[])),
                ("kerf", if kerf.is_truthy() { kerf } else { 1.5.into() }),
            ]);
            c = self.h.call("newCarve", &[p, o]);
            let inp: HtmlInputElement = self.el("sim-thick").unchecked_into();
            inp.set_placeholder(&js_str(auto));
            if !yes(self.thick_override.get()) {
                inp.set_value("");
            }
        }
        let old = get(&self.view, "material");
        if old.is_truthy() && old != c {
            mcall(&old, "setRemote", &[JsValue::NULL]); // alte Rust-Sitzung schließen
        }
        self.vset("material", &c);
        let roller = self.h.call("rollerDia", &[prog]);
        self.vset("rollerDia", &roller);
        self.vset("materialFailed", &false.into());
        self.set_look();
        self.carve_shown.set(-1.0);
        if sync {
            self.vcall("syncMaterial", &[]);
        }
        self.vcall("invalidate", &[]);
        self.update_carve_ui(true);
    }

    /// Aussehen: gewählte Material-Ansicht, sonst Birke (Laser/Fräse) bzw. Stahlblech (Plasma)
    fn set_look(&self) {
        let l = self.h.call("look", &[]);
        self.vset("materialLook", &l);
    }

    /// Knöpfe, Fortschritt und Warnungen des Materials (jedes Bild – baut nur bei Änderungen neu)
    fn update_carve_ui(&self, force: bool) {
        let c = get(&self.view, "material");
        let can = c.is_truthy() && !get(&self.view, "materialFailed").is_truthy();
        let on = can && get(&self.view, "showMaterial").is_truthy();
        let show = self.show_material.get();
        if self.lathe_on.get() {
            if !force {
                return;
            }
            self.display("sim-mat-seg", "flex");
            self.display("sim-machine-row", "none");
            self.display("sim-thick-row", "none");
            self.toggle("sim-mat-on", "active", show);
            self.toggle("sim-mat-off", "active", !show);
            self.display("sim-legend-paths", if show { "none" } else { "flex" });
            self.display("sim-legend-mat", if show { "flex" } else { "none" });
            let ls = self.h.call("latheStock", &[]);
            self.text(
                "sim-legend-mat",
                &format!("🔩 {}", self.tv("sim.latheStock", &[("d", get(&ls, "d")), ("l", get(&ls, "l"))])),
            );
            self.display("sim-carve-busy", "none");
            self.show_lathe();
            if show {
                match self.prog() {
                    Some(p) if self.started.get() => {
                        let (r, i) = self.pos(&p, self.sim_time.get());
                        self.sync_lathe(i, num(&r, "frac"));
                    }
                    _ => self.sync_lathe(-1.0, 0.0),
                }
            }
            let warn = if show {
                arr(&get(&self.lathe.borrow(), "warnings"))
            } else {
                vec![]
            };
            self.display("sim-warn-box", if warn.is_empty() { "none" } else { "flex" });
            if !warn.is_empty() {
                self.text("sim-warn-n", &warn.len().to_string());
                let rapid = self.t("sim.warn.rapid");
                let html: String = warn
                    .iter()
                    .map(|l| {
                        let l = l.as_f64().unwrap_or(f64::NAN);
                        format!(
                            "<div class=\"sim-warn-row\" data-wline=\"{}\"><b>{}</b> {rapid}</div>",
                            js_str(l),
                            self.tv("sim.warnLine", &[("n", (l + 1.0).into())])
                        )
                    })
                    .collect();
                self.el("sim-warn-list").set_inner_html(&html);
            }
            self.carve_shown.set(-1.0);
            return;
        }
        if force {
            self.display("sim-mat-seg", if can { "flex" } else { "none" });
            let cyl = get(&c, "cyl");
            let cyl_mill = cyl.is_truthy() && get(&c, "kind").as_string().as_deref() == Some("mill");
            self.display("sim-thick-row", if on && !cyl_mill { "flex" } else { "none" });
            self.display("sim-machine-row", if on { "" } else { "none" });
            self.toggle("sim-mat-on", "active", on);
            self.toggle("sim-mat-off", "active", can && !on);
            self.display("sim-legend-paths", if on { "none" } else { "flex" });
            self.display("sim-legend-mat", if on { "flex" } else { "none" });
            if c.is_truthy() {
                let icon = if get(&c, "kind").as_string().as_deref() == Some("plasma") {
                    "▦ "
                } else {
                    "🪵 "
                };
                let along = fixed(num(&c, "nx") * num(&c, "cell"), 0);
                let s = if cyl.is_truthy() {
                    let shape = jstr(&get(&get(&cyl, "stock"), "shape"));
                    if shape == "round" {
                        self.tv("sim.stockCyl", &[("d", fixed(num(&cyl, "R") * 2.0, 1).into()), ("l", along.into())])
                    } else {
                        self.tv(
                            "sim.stockBody",
                            &[("name", self.t(&format!("rot.shape.{shape}")).into()), ("l", along.into())],
                        )
                    }
                } else {
                    self.tv(
                        "sim.stockSize",
                        &[
                            ("w", along.into()),
                            ("h", fixed(num(&c, "ny") * num(&c, "cell"), 0).into()),
                            ("t", fixed(num(&c, "T"), 1).into()),
                        ],
                    )
                };
                self.text("sim-legend-mat", &format!("{icon}{s}"));
            }
            if get(&self.view, "materialFailed").is_truthy() && get(&self.view, "showMaterial").is_truthy() && !self.gl_warned.get() {
                self.gl_warned.set(true);
                self.log(&self.t("sim.noGlMaterial"));
            }
        }
        let show_busy = on && get(&c, "busy").is_truthy() && num(&c, "progress") < 0.995;
        self.display("sim-carve-busy", if show_busy { "block" } else { "none" });
        if show_busy {
            self.text(
                "sim-carve-busy",
                &self.tv("sim.carving", &[("p", Math::round(num(&c, "progress") * 100.0).into())]),
            );
        }
        // Warnungen
        let ver = if on { num(&c, "warnVersion") } else { -2.0 };
        if !force && ver == self.carve_shown.get() {
            return;
        }
        self.carve_shown.set(ver);
        let list = if on { arr(&get(&c, "warnings")) } else { vec![] };
        self.display("sim-warn-box", if list.is_empty() { "none" } else { "flex" });
        if list.is_empty() {
            return;
        }
        self.text("sim-warn-n", &list.len().to_string());
        let mut html = String::new();
        for w in list.iter().take(200) {
            let line = num(w, "line");
            html += &format!(
                "<div class=\"sim-warn-row\" data-wline=\"{}\"><b>{}</b> {}</div>",
                js_str(line),
                self.tv("sim.warnLine", &[("n", (line + 1.0).into())]),
                self.t(warn_key(&jstr(&get(w, "kind"))))
            );
        }
        if list.len() > 200 {
            html += &format!("<div class=\"sim-muted\">… +{}</div>", list.len() - 200);
        }
        self.el("sim-warn-list").set_inner_html(&html);
    }

    // -------------------------------------------------- G-Code-Liste

    /// Zeile auswählen und ihre Bahn hervorheben (-1 = nichts)
    fn select_line(&self, line: f64) {
        self.hi_line.set(line);
        self.vcall("setHighlight", &[line.into()]);
        if self.editing.get() {
            self.sel_line.set(line);
            self.update_edit_ui();
        }
    }
    fn scroll_top(code: &HtmlElement) -> f64 {
        num(code, "scrollTop")
    }
    /// (Höhe, umgerechnet?, größte Scroll-Lage, größte obere Zeile)
    fn list_geom(n: f64, code: &HtmlElement) -> (f64, bool, f64, f64) {
        let full = n * ROW_H;
        let h = Math::min(full, LIST_MAX_H);
        let view = code.client_height() as f64;
        (h, full > h, Math::max(1.0, h - view), Math::max(0.0, n - view / ROW_H))
    }
    /// Zeile (mit Bruchteil) am oberen Rand der Liste
    fn top_line_of(n: f64, code: &HtmlElement) -> f64 {
        let (_, scaled, max_scroll, max_line) = Self::list_geom(n, code);
        if scaled {
            (Self::scroll_top(code) / max_scroll) * max_line
        } else {
            Self::scroll_top(code) / ROW_H
        }
    }
    /// Scroll-Lage, bei der diese Zeile oben steht
    fn scroll_for_line(n: f64, code: &HtmlElement, line: f64) -> f64 {
        let (_, scaled, max_scroll, max_line) = Self::list_geom(n, code);
        if scaled {
            (Math::max(0.0, Math::min(max_line, line)) / Math::max(1.0, max_line)) * max_scroll
        } else {
            Math::max(0.0, line * ROW_H)
        }
    }
    /// Zeilen der Liste: beim Bearbeiten der Entwurf, sonst das Programm
    fn shown_lines(&self) -> JsValue {
        if self.editing.get() {
            self.draft.borrow().clone().into()
        } else {
            self.prog().map(|p| get(&p, "lines")).unwrap_or(JsValue::UNDEFINED)
        }
    }

    fn scroll_code_to(&self, line: f64, pick_only: bool) {
        if !pick_only {
            self.list_line.set(line);
        }
        let code = self.el("sim-code");
        let n = if self.prog().is_some() { len(&self.shown_lines()) } else { 0.0 };
        let ch = code.client_height() as f64;
        let rel = (line - Self::top_line_of(n, &code)) * ROW_H; // Lage der Zeile im sichtbaren Ausschnitt
        if rel < ROW_H * 2.0 || rel > ch - ROW_H * 3.0 {
            let top = Self::scroll_for_line(n, &code, line - ch / 2.0 / ROW_H);
            let _ = Reflect::set(&code, &"scrollTop".into(), &top.into());
        }
        self.render_code_list();
    }

    fn render_code_list(&self) {
        let code = self.el("sim-code");
        let inner = self.el("sim-code-inner");
        if self.prog().is_none() {
            let _ = inner.style().set_property("height", "0px");
            inner.set_inner_html("");
            return;
        }
        let lines = self.shown_lines();
        let n = len(&lines);
        let (h, scaled, _, _) = Self::list_geom(n, &code);
        let _ = inner.style().set_property("height", &format!("{}px", js_str(h)));
        let top = Self::top_line_of(n, &code);
        let st = Self::scroll_top(&code);
        // Lage einer Zeile in der Liste: normal i × 18; bei sehr langen Programmen relativ zur sichtbaren Stelle
        let row_top = |i: f64| if scaled { st + (i - top) * ROW_H } else { i * ROW_H };
        let first = Math::max(0.0, Math::floor(top) - 5.0);
        let last = Math::min(n, first + Math::ceil(code.client_height() as f64 / ROW_H) + 10.0);
        let started = self.started.get();
        let cur = if started { self.list_line.get() } else { -1.0 };
        let floor = if self.editing.get() { self.edit_floor() } else { 0.0 };
        let hi = self.hi_line.get();
        let ed_row = self.ed_row.get();
        let has_input = self.ed_input.borrow().is_some();
        let breaks = self.breaks.borrow().clone();
        let mut html = String::new();
        let mut i = first;
        while i < last {
            let mut cls = String::new();
            if i == cur {
                cls += " cur";
            }
            if started && i < cur {
                cls += " done";
            }
            if i == hi {
                cls += " hi";
            }
            if i < floor {
                cls += " locked";
            }
            if i == ed_row && has_input {
                html += &format!(
                    "<div class=\"sim-row edit{cls}\" data-line=\"{}\" style=\"top:{}px\"><span>{}</span><i id=\"sim-ed-slot\"></i></div>",
                    js_str(i),
                    js_str(row_top(i)),
                    js_str(i + 1.0)
                );
                i += 1.0;
                continue;
            }
            // G-Code aus Dateien ist fremder Text -> lineHtml maskiert jedes Stück
            let txt = jstr(
                &self
                    .h
                    .call("lineHtml", &[Reflect::get(&lines, &i.into()).unwrap_or(JsValue::UNDEFINED)]),
            );
            html += &format!(
                "<div class=\"sim-row{cls}\" data-line=\"{}\" style=\"top:{}px\"><span class=\"sim-ln{}\">{}</span>{}</div>",
                js_str(i),
                js_str(row_top(i)),
                if breaks.contains(&i) { " bp" } else { "" },
                if i < floor { "🔒".to_string() } else { js_str(i + 1.0) },
                if txt.is_empty() { "&nbsp;" } else { &txt }
            );
            i += 1.0;
        }
        // offenes Eingabefeld beim Neuaufbau behalten (Fokus und Cursor bleiben)
        let inp = self.ed_input.borrow().clone();
        let focused = inp
            .as_ref()
            .map(|e| doc().active_element().map(|a| a == *e.unchecked_ref::<Element>()).unwrap_or(false))
            .unwrap_or(false);
        let caret = inp.as_ref().and_then(|e| e.selection_start().ok().flatten());
        self.rerendering.set(true);
        inner.set_inner_html(&html);
        if let (Ok(Some(slot)), Some(e)) = (inner.query_selector("#sim-ed-slot"), inp) {
            let _ = slot.replace_with_with_node_1(&e);
            if focused {
                let _ = e.focus();
                if let Some(c) = caret {
                    let _ = e.set_selection_range(c, c);
                }
            }
        }
        self.rerendering.set(false);
    }

    // -------------------------------------------------- G-Code bearbeiten

    fn is_live_job(&self) -> bool {
        self.source_is("job") && self.running()
    }
    /// erste änderbare Zeile (laufender Job: alles davor ist gesendet oder zu nah dran)
    fn edit_floor(&self) -> f64 {
        if !self.edit_live.get() {
            return 0.0;
        }
        let f = self.h.call("liveEditFloor", &[]);
        if f.is_null() {
            f64::INFINITY
        } else {
            f.as_f64().unwrap_or(f64::NAN)
        }
    }
    fn draft_len(&self) -> f64 {
        self.draft.borrow().length() as f64
    }
    fn draft_at(&self, i: f64) -> JsValue {
        Reflect::get(&self.draft.borrow(), &i.into()).unwrap_or(JsValue::UNDEFINED)
    }

    fn enter_edit(self: &P) {
        let Some(p) = self.prog() else { return };
        if self.editing.get() {
            return;
        }
        if self.is_live_job() && self.h.call("liveEditFloor", &[]).is_null() {
            let m = self.t("sim.ed.err.unsupported");
            self.show_edit_msg(&m);
            self.log(&m);
            return;
        }
        self.playing.set(false);
        self.editing.set(true);
        self.edit_live.set(self.is_live_job());
        let lines: Array = get(&p, "lines").unchecked_into();
        *self.draft.borrow_mut() = lines.slice(0, lines.length());
        *self.edit_base.borrow_mut() = lines;
        self.undo.borrow_mut().clear();
        self.redo.borrow_mut().clear();
        let hi = self.hi_line.get();
        self.sel_line.set(if hi >= 0.0 {
            hi
        } else if self.started.get() {
            self.list_line.get()
        } else {
            -1.0
        });
        self.show_edit_msg("");
        self.update_edit_ui();
        self.render_code_list();
    }

    /// Bearbeitung beenden; discard = Änderungen verwerfen (Anzeige zurück auf den Ausgangstext)
    fn leave_edit(self: &P, discard: bool) {
        if !self.editing.get() {
            return;
        }
        let base = self.edit_base.borrow().clone();
        let changed = first_diff(&self.draft.borrow(), &base).is_finite();
        self.close_edit();
        if discard && changed && self.prog().is_some() {
            let src = self.source.borrow().clone();
            let p = self.parse_sim(&base, &src);
            *self.prog.borrow_mut() = p.clone();
            let h = self.h.call("haltsOf", &[base.into()]);
            *self.halts.borrow_mut() = h;
            self.vcall("replaceProgram", &[p.clone()]);
            self.rebuild_carve(true, "edit discarded");
            if self.source_is("job") && self.running() {
                let cl = num(&self.stream(), "currentLine");
                self.sim_time.set(self.time_before_line(&p, cl));
            }
            self.update_info();
            self.apply_time(false, false);
        }
        self.update_edit_ui();
        self.render_code_list();
    }

    fn close_edit(&self) {
        self.editing.set(false);
        self.edit_live.set(false);
        self.ed_row.set(-1.0);
        *self.ed_input.borrow_mut() = None;
        self.undo.borrow_mut().clear();
        self.redo.borrow_mut().clear();
    }

    /// neuen Entwurf übernehmen (mit Rückgängig), neu einlesen und zeichnen
    fn change(self: &P, next: Array, sel: f64) {
        let d = self.draft.borrow().clone();
        {
            let mut u = self.undo.borrow_mut();
            u.push(d);
            if u.len() > 200 {
                u.remove(0);
            }
        }
        self.redo.borrow_mut().clear();
        self.set_draft(next, sel);
    }

    fn set_draft(self: &P, next: Array, sel: f64) {
        let n = next.length() as f64;
        *self.draft.borrow_mut() = next.clone();
        self.breaks.borrow_mut().clear(); // Zeilen verschieben sich beim Bearbeiten
        self.sel_line.set(Math::min(sel, n - 1.0));
        self.hi_line.set(self.sel_line.get());
        let src = self.source.borrow().clone();
        let p = self.parse_sim(&next, &src);
        *self.prog.borrow_mut() = p.clone();
        let h = self.h.call("haltsOf", &[next.into()]);
        *self.halts.borrow_mut() = h;
        self.vcall("replaceProgram", &[p.clone()]);
        self.rebuild_carve(true, "edited");
        self.vcall("setHighlight", &[self.hi_line.get().into()]);
        self.sim_time.set(Math::min(self.sim_time.get(), num(&p, "totalTime")));
        self.update_info();
        self.apply_time(false, false);
        self.show_edit_msg("");
        self.update_edit_ui();
    }

    fn undo_redo(self: &P, back: bool) {
        let (from, to) = if back { (&self.undo, &self.redo) } else { (&self.redo, &self.undo) };
        if !self.editing.get() || from.borrow().is_empty() {
            return;
        }
        self.close_input(false);
        let Some(prev) = from.borrow_mut().pop() else { return };
        // gesperrte Zeilen dürfen auch durch Rückgängig nicht zurückkommen
        let d = self.draft.borrow().clone();
        if first_diff(&prev, &d) < self.edit_floor() {
            from.borrow_mut().push(prev);
            self.show_edit_msg(&self.t("sim.ed.err.locked"));
            return;
        }
        to.borrow_mut().push(d);
        let sel = Math::min(self.sel_line.get(), prev.length() as f64 - 1.0);
        self.set_draft(prev, sel);
    }

    fn locked_msg(&self, line: f64) -> bool {
        if line >= self.edit_floor() {
            return false;
        }
        self.show_edit_msg(&self.t("sim.ed.err.locked"));
        true
    }

    fn delete_selected(self: &P) {
        let sel = self.sel_line.get();
        if !self.editing.get() || sel < 0.0 || sel >= self.draft_len() || self.locked_msg(sel) {
            return;
        }
        self.close_input(false);
        let d = self.draft.borrow().clone();
        let sel = self.sel_line.get();
        let next = without(&d, sel);
        let n = next.length() as f64;
        self.change(next, Math::min(sel, n - 1.0));
        self.render_code_list();
    }

    /// Zeile nach der ausgewählten einfügen (ohne Auswahl: am Ende)
    fn insert_line(self: &P, kind: &str) {
        if !self.editing.get() {
            return;
        }
        self.close_input(true);
        let sel = self.sel_line.get();
        let at = if sel >= 0.0 { sel + 1.0 } else { self.draft_len() };
        if self.locked_msg(at) {
            return;
        }
        let d = self.draft.borrow().clone();
        let sn = kind.strip_prefix("sn:").and_then(|id| {
            arr(&get(&self.h.0, "snippets"))
                .into_iter()
                .find(|x| get(x, "id").as_string().as_deref() == Some(id))
        });
        if let Some(sn) = sn {
            let add: Array = get(&sn, "lines").unchecked_into();
            let all = d.slice(0, at as u32).concat(&add).concat(&d.slice(at as u32, d.length()));
            self.change(all, at);
            self.scroll_code_to(at, true);
            return;
        }
        let text = match kind {
            "M0" => format!("M0 ({})", ascii(&jstr(&self.h.call("tMm", &["sim.ed.insPause".into()])))),
            "G4" => "G4 P1".to_string(),
            "F" => format!("F{}", js_str(self.guess_feed(at))),
            _ => String::new(),
        };
        let next = d.slice(0, at as u32);
        next.push(&text.into());
        let next = next.concat(&d.slice(at as u32, d.length()));
        self.change(next, at);
        if kind == "blank" || kind == "F" {
            self.open_input(at);
        } else {
            self.scroll_code_to(at, true);
        }
    }

    /// Vorschub an dieser Stelle (letztes F davor) – als Vorschlag zum Ändern
    fn guess_feed(&self, at: f64) -> f64 {
        let r = re("F\\s*([\\d.]+)", "i");
        let mut i = at - 1.0;
        while i >= 0.0 {
            let s = jstr(&self.draft_at(i));
            let s = replace(&replace(&s, &re("\\([^)]*\\)", "g"), ""), &re(";.*$", ""), "");
            if let Some(m) = r.exec(&s) {
                return Math::round(parse_float(&jstr(&m.get(1))));
            }
            i -= 1.0;
        }
        1000.0
    }

    fn open_input(self: &P, line: f64) {
        if !self.editing.get() || line < 0.0 || line >= self.draft_len() {
            return;
        }
        if self.locked_msg(line) {
            return;
        }
        self.close_input(true);
        self.sel_line.set(line);
        self.hi_line.set(line);
        self.vcall("setHighlight", &[line.into()]);
        let Ok(inp) = doc()
            .create_element("input")
            .and_then(|e| e.dyn_into::<HtmlInputElement>().map_err(|e| e.into()))
        else {
            return;
        };
        inp.set_class_name("sim-ed-input");
        inp.set_value(&jstr(&self.draft_at(line)));
        inp.set_spellcheck(false);
        {
            let s = self.clone();
            listen::<KeyboardEvent>(&inp, "keydown", move |e| {
                let k = e.key();
                if k == "Enter" {
                    s.close_input(true);
                    e.prevent_default();
                } else if k == "Escape" {
                    s.close_input(false);
                    e.prevent_default();
                } else if k == "ArrowDown" || k == "ArrowUp" {
                    let to = line + if k == "ArrowDown" { 1.0 } else { -1.0 };
                    s.close_input(true);
                    if to >= 0.0 && to < s.draft_len() {
                        s.open_input(to);
                    }
                    e.prevent_default();
                }
                e.stop_propagation();
            });
        }
        {
            let s = self.clone();
            let me = inp.clone();
            listen::<Event>(&inp, "blur", move |_| {
                let same = s.ed_input.borrow().as_ref().map(|x| *x == me).unwrap_or(false);
                if !s.rerendering.get() && same {
                    s.close_input(true);
                }
            });
        }
        *self.ed_input.borrow_mut() = Some(inp.clone());
        self.ed_row.set(line);
        self.scroll_code_to(line, true);
        let _ = inp.focus();
        let l = inp.value().encode_utf16().count() as u32;
        let _ = inp.set_selection_range(l, l);
        self.update_edit_ui();
    }

    /// Eingabefeld schließen; commit = Text übernehmen (leer = Zeile löschen)
    fn close_input(self: &P, commit: bool) {
        let row = self.ed_row.get();
        let Some(inp) = self.ed_input.borrow_mut().take() else { return };
        self.ed_row.set(-1.0);
        if commit && row >= 0.0 && row < self.draft_len() && row >= self.edit_floor() {
            let v = trim(&replace(&inp.value(), &re("[\\r\\n]+", "g"), " "));
            let d = self.draft.borrow().clone();
            let cur = Reflect::get(&d, &row.into()).unwrap_or(JsValue::UNDEFINED);
            let next = d.slice(0, d.length());
            if JsValue::from_str(&v) != cur {
                if v.is_empty() {
                    let next = without(&d, row);
                    let n = next.length() as f64;
                    self.change(next, Math::min(row, n - 1.0));
                } else {
                    next.set(row as u32, v.as_str().into());
                    let n = next.length() as f64;
                    self.change(next, Math::min(row, n - 1.0));
                }
                if self.edit_live.get() && re("^F\\s*[\\d.]+$", "i").test(&v) {
                    self.show_edit_msg(&self.t("sim.ed.feedHint"));
                }
            } else if v.is_empty() {
                // neu eingefügte, leer gelassene Zeile wieder weg
                let next = without(&d, row);
                let n = next.length() as f64;
                self.change(next, Math::min(row, n - 1.0));
            }
        }
        self.render_code_list();
    }

    /// Tasten im Bearbeiten-Modus (Liste hat den Fokus, kein Eingabefeld). true = verarbeitet
    fn edit_key(self: &P, e: &KeyboardEvent) -> bool {
        let m = e.ctrl_key() || e.meta_key();
        let k = e.key();
        let kl = lower(&k);
        if m && kl == "z" {
            self.undo_redo(!e.shift_key());
            return true;
        }
        if m && kl == "y" {
            self.undo_redo(false);
            return true;
        }
        if k == "Delete" || k == "Backspace" {
            self.delete_selected();
            return true;
        }
        if k == "Enter" {
            if self.sel_line.get() >= 0.0 {
                self.open_input(self.sel_line.get());
            }
            return true;
        }
        if k == "Escape" {
            self.leave_edit(true);
            return true;
        }
        if k == "ArrowDown" || k == "ArrowUp" {
            let step = if k == "ArrowDown" { 1.0 } else { -1.0 };
            let to = Math::max(0.0, Math::min(self.draft_len() - 1.0, self.sel_line.get() + step));
            self.select_line(to);
            self.scroll_code_to(to, true);
            return true;
        }
        false
    }

    async fn apply_edit(self: P) {
        if !self.editing.get() || self.prog().is_none() {
            return;
        }
        self.close_input(true);
        let lines = self.draft.borrow().clone();
        if self.edit_live.get() && self.is_live_job() {
            let d = first_diff(&lines, &self.edit_base.borrow());
            if d.is_infinite() {
                self.leave_edit(false);
                return;
            }
            let q = self.tv("sim.ed.confirmLive", &[("n", (d + 1.0).into())]);
            let ok = web_sys::window().and_then(|w| w.confirm_with_message(&q).ok()).unwrap_or(false);
            if !ok {
                return;
            }
            let pr = self.h.call("patchRunningJob", &[lines.into()]);
            let err = match pr.dyn_into::<Promise>() {
                Ok(pr) => match JsFuture::from(pr).await {
                    Ok(v) => v,
                    Err(_) => return,
                },
                Err(v) => v,
            };
            if err.is_truthy() {
                let e = jstr(&err);
                let key = format!("sim.ed.err.{}", replace(&e, &re("\\s+", "g"), ""));
                let tk = self.t(&key);
                let msg = if tk != key {
                    tk
                } else {
                    self.tv("sim.ed.err.other", &[("e", e.into())])
                };
                self.show_edit_msg(&msg);
                self.log(&msg);
                return;
            }
            self.log(&self.tv("sim.ed.patched", &[("n", (d + 1.0).into())]));
            self.close_edit();
            self.update_edit_ui();
            self.render_code_list();
            return;
        }
        if self.running() {
            self.show_edit_msg(&self.t("stream.alreadyRunning"));
            return;
        }
        self.keep_view_once.set(true);
        // Beispiel oder Datei: fremder G-Code, mit Prüfung
        let label = self.label.borrow().clone();
        let label: JsValue = if label.is_truthy() { label } else { self.t("sim.loadedJob").into() };
        let check = self.source_is("example") || (self.source_is("job") && get(&self.stream(), "fromFile").is_truthy());
        let text = lines.join("\n");
        if !self.h.call("loadGcode", &[text.into(), label, check.into()]).is_truthy() {
            self.keep_view_once.set(false);
            return;
        }
        // cnc-job-loaded hat die Bearbeitung beendet und den neuen Job angezeigt
        self.log(&self.t("sim.ed.applied"));
    }

    fn show_edit_msg(&self, msg: &str) {
        self.text("sim-ed-msg", msg);
        self.display("sim-ed-msg", if msg.is_empty() { "none" } else { "block" });
        if !msg.is_empty() {
            self.display("sim-ed-note", "flex");
        }
    }

    fn update_edit_ui(&self) {
        let has = self.prog().is_some();
        let editing = self.editing.get();
        self.disable("sim-ed-toggle", !has);
        self.toggle("sim-ed-toggle", "active", editing);
        self.display("sim-ed-bar", if editing { "flex" } else { "none" });
        let msg_shown = !self.el("sim-ed-msg").text_content().unwrap_or_default().is_empty();
        self.display("sim-ed-note", if editing || msg_shown { "flex" } else { "none" });
        if !editing {
            self.text("sim-ed-hint", "");
            self.display("sim-ed-ov", "none");
            return;
        }
        self.disable("sim-ed-undo", self.undo.borrow().is_empty());
        self.disable("sim-ed-redo", self.redo.borrow().is_empty());
        let floor = self.edit_floor();
        let sel = self.sel_line.get();
        self.disable("sim-ed-del", sel < 0.0 || sel < floor);
        self.disable("sim-ed-change", sel < 0.0 || sel < floor);
        let unchanged = first_diff(&self.draft.borrow(), &self.edit_base.borrow()).is_infinite();
        self.disable("sim-ed-apply", self.undo.borrow().is_empty() && unchanged);
        let hint = if self.edit_live.get() {
            if floor.is_infinite() && floor > 0.0 {
                self.t("sim.ed.err.unsupported")
            } else if floor >= self.draft_len() {
                self.t("sim.ed.liveAllSent")
            } else {
                self.tv("sim.ed.liveLocked", &[("n", floor.into())])
            }
        } else {
            self.t("sim.ed.hint")
        };
        self.text("sim-ed-hint", &hint);
        let m = self.h.call("machine", &[]);
        let ov = self.edit_live.get() && self.on_machine() && get(&m, "connected").is_truthy();
        self.display("sim-ed-ov", if ov { "flex" } else { "none" });
        if ov {
            let o = get(&get(&m, "status"), "ov");
            self.text(
                "sim-ed-ovf",
                &format!("{} %", jstr(&Reflect::get_u32(&o, 0).unwrap_or(JsValue::UNDEFINED))),
            );
            self.text(
                "sim-ed-ovs",
                &format!("{} %", jstr(&Reflect::get_u32(&o, 2).unwrap_or(JsValue::UNDEFINED))),
            );
        }
    }
}

/// `a.slice()` ohne die Zeile `row` (wie splice(row, 1))
fn without(a: &Array, row: f64) -> Array {
    let r = row as u32;
    a.slice(0, r).concat(&a.slice(r + 1, a.length()))
}
/// erste Stelle, an der sich zwei Zeilen-Listen unterscheiden (gleich = ∞)
fn first_diff(a: &Array, b: &Array) -> f64 {
    let (la, lb) = (a.length(), b.length());
    let mut i = 0;
    while i < la && i < lb && a.get(i) == b.get(i) {
        i += 1;
    }
    if i == la && i == lb {
        f64::INFINITY
    } else {
        i as f64
    }
}

/// Vorlage des Reiters ausfüllen: T("k") = Text mit data-i18n, tip("k") = Hinweis, t("k") = nur der Text
fn shell_html(h: &Host, speed: f64) -> String {
    let big = |k: &str| format!("<span data-i18n=\"{k}\">{}</span>", esc_html(&h.t(k)));
    let tip = |k: &str| format!("data-i18n-tip=\"{k}\" data-tip=\"{}\"", esc_attr(&h.t(k)));
    let mut out = String::new();
    let mut rest = SHELL;
    while let Some(i) = rest.find("${") {
        out += &rest[..i];
        let r = &rest[i + 2..];
        let j = r.find('}').unwrap_or(r.len());
        let e = &r[..j];
        rest = &r[(j + 1).min(r.len())..];
        let key = |pre: &str| e.strip_prefix(pre).and_then(|x| x.strip_suffix("\")")).unwrap_or("");
        out += &match e {
            "EXAMPLES" => arr(&get(&h.0, "examples"))
                .iter()
                .map(|x| {
                    let id = jstr(&get(x, "id"));
                    format!("<option value=\"{id}\">{}</option>", h.t(&format!("sim.ex.{id}")))
                })
                .collect::<String>(),
            "SNIPPETS" => arr(&get(&h.0, "snippets"))
                .iter()
                .map(|x| {
                    let id = jstr(&get(x, "id"));
                    format!("<option value=\"sn:{id}\">{}</option>", h.t(&format!("sim.sn.{id}")))
                })
                .collect::<String>(),
            "SPEEDS" => SPEEDS
                .iter()
                .map(|s| {
                    let v = js_str(*s);
                    format!("<option value=\"{v}\" {}>{v}×</option>", if *s == speed { "selected" } else { "" })
                })
                .collect::<String>(),
            _ if e.starts_with("T(\"") => big(key("T(\"")),
            _ if e.starts_with("tip(\"") => tip(key("tip(\"")),
            _ => h.t(key("t(\"")),
        };
    }
    out + rest
}

fn local_get(k: &str) -> Option<String> {
    storage().and_then(|s| s.get_item(k).ok().flatten())
}
fn local_set(k: &str, v: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(k, v);
    }
}
fn input_of(e: &Event) -> Option<HtmlInputElement> {
    e.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
}
fn detail(e: &JsValue) -> JsValue {
    get(e, "detail")
}

/// Reiter aufbauen (container = #tab-sim). Gibt { setProgram(lines, name, src), isLive() } zurück
#[wasm_bindgen]
pub fn sim_open(container: HtmlElement, host: JsValue) -> Result<JsValue, JsValue> {
    let h = Host(host);
    let speed = 10.0;
    container.set_inner_html(&shell_html(&h, speed));
    let q = |id: &str| -> Result<HtmlElement, JsValue> {
        container
            .query_selector(&format!("#{id}"))?
            .ok_or_else(|| JsValue::from_str(id))?
            .dyn_into::<HtmlElement>()
            .map_err(|_| id.into())
    };
    let canvas: HtmlCanvasElement = q("sim-canvas")?.dyn_into().map_err(|_| JsValue::from_str("canvas"))?;
    let view = h.call("newView", &[canvas.clone().into()]);
    let show_material = local_get(KEY_MATERIAL).as_deref() != Some("0");
    let s: P = Rc::new(S {
        h,
        root: container.clone(),
        view,
        lathe: RefCell::new(JsValue::UNDEFINED),
        lathe_on: Cell::new(false),
        lathe_prog: RefCell::new(JsValue::NULL),
        prog: RefCell::new(JsValue::NULL),
        source: RefCell::new("none".into()),
        label: RefCell::new("".into()),
        sim_time: Cell::new(0.0),
        playing: Cell::new(false),
        started: Cell::new(false),
        speed: Cell::new(speed),
        single: Cell::new(false),
        stop_at_halts: Cell::new(true),
        breaks: RefCell::new(vec![]),
        halts: RefCell::new(Array::new().into()),
        feed_pct: Cell::new(100.0),
        live: Cell::new(false),
        last_frame: Cell::new(0.0),
        hi_line: Cell::new(-1.0),
        keep_view_once: Cell::new(false),
        load_seq: Cell::new(0),
        preparing: Cell::new(false),
        live_idx: Cell::new(0.0),
        live_max_line: Cell::new(0.0),
        live_t: Cell::new(0.0),
        live_at: Cell::new(0.0),
        live_rate: Cell::new(1.0),
        live_frame: Cell::new(0.0),
        editing: Cell::new(false),
        edit_live: Cell::new(false),
        edit_base: RefCell::new(Array::new()),
        draft: RefCell::new(Array::new()),
        undo: RefCell::new(vec![]),
        redo: RefCell::new(vec![]),
        sel_line: Cell::new(-1.0),
        ed_row: Cell::new(-1.0),
        ed_input: RefCell::new(None),
        rerendering: Cell::new(false),
        show_material: Cell::new(show_material),
        thick_override: Cell::new(0.0),
        carve_shown: Cell::new(-1.0),
        gl_warned: Cell::new(false),
        applied_line: Cell::new(-1.0),
        applied_prog: RefCell::new(JsValue::NULL),
        carve_prog: RefCell::new(JsValue::NULL),
        list_line: Cell::new(-1.0),
        notes_logged: WeakSet::new(),
    });
    let win: web_sys::EventTarget = web_sys::window().ok_or("no window")?.into();
    let click = |id: &str, f: Box<dyn Fn()>| -> Result<(), JsValue> {
        listen::<Event>(&q(id)?, "click", move |_| f());
        Ok(())
    };

    // Bahn angeklickt -> Zeile zeigen (und die Simulation dorthin, wenn kein echter Job läuft)
    {
        let s2 = s.clone();
        let cb = Closure::<dyn Fn(f64, f64)>::new(move |line: f64, mv: f64| {
            if s2.prog().is_none() {
                return;
            }
            s2.select_line(line);
            if line < 0.0 {
                return;
            }
            if !s2.live.get() && mv >= 0.0 {
                s2.playing.set(false);
                s2.seek(s2.move_end(mv));
            }
            s2.scroll_code_to(line, true);
        })
        .into_js_value();
        s.vset("onPick", &cb);
    }

    // Messen: zwei Punkte anklicken
    let show_measure = {
        let s2 = s.clone();
        Rc::new(move |pts: JsValue, hover: JsValue| {
            let n = |v: f64| fixed(v, 2);
            let at = |p: &JsValue| format!("X {}  Y {}  Z {}", n(num(p, "x")), n(num(p, "y")), n(num(p, "z")));
            let pts_v = arr(&pts);
            let mut lines: Vec<String> = vec![];
            if pts_v.len() == 2 {
                let m = s2.h.call("measured", &[pts_v[0].clone(), pts_v[1].clone()]);
                lines.push(format!("{} {} mm", s2.t("sim.mDist"), n(num(&m, "d3"))));
                lines.push(format!("ΔX {}  ΔY {}  ΔZ {}", n(num(&m, "dx")), n(num(&m, "dy")), n(num(&m, "dz"))));
                lines.push(format!("{} {} mm · {}°", s2.t("sim.mFlat"), n(num(&m, "xy")), n(num(&m, "angle"))));
            } else {
                let rot = s2.prog().map(|p| get(&p, "rotary").is_truthy()).unwrap_or(false);
                lines.push(s2.t(if !pts_v.is_empty() {
                    "sim.mSecond"
                } else if rot {
                    "sim.mRotary"
                } else {
                    "sim.mFirst"
                }));
            }
            if hover.is_truthy() {
                lines.push(at(&hover));
            }
            let mat = get(&s2.view, "material");
            if get(&s2.view, "materialOn").is_truthy()
                && mat.is_truthy()
                && pts_v.iter().any(|p| get(p, "kind").as_string().as_deref() == Some("surface"))
            {
                lines.push(s2.tv("sim.mAcc", &[("c", fixed(num(&mat, "cell"), 2).into())]));
            }
            s2.text("sim-measure-box", &lines.join("\n"));
        })
    };
    {
        let f = show_measure.clone();
        let cb = Closure::<dyn Fn(JsValue, JsValue)>::new(move |a, b| f(a, b)).into_js_value();
        s.vset("onMeasure", &cb);
    }
    let set_measure = {
        let s2 = s.clone();
        let f = show_measure.clone();
        Rc::new(move |on: bool| {
            s2.vcall("setMeasuring", &[on.into()]);
            s2.toggle("sim-measure", "active", on);
            let _ = s2
                .el("sim-measure")
                .set_attribute("aria-pressed", if on { "true" } else { "false" });
            s2.display("sim-measure-box", if on { "" } else { "none" });
            if on {
                f(Array::new().into(), JsValue::NULL);
            }
        })
    };
    {
        let s2 = s.clone();
        let f = set_measure.clone();
        click("sim-measure", Box::new(move || f(!get(&s2.view, "measuring").is_truthy())))?;
    }

    // Canvas-Größe an den Platz anpassen
    {
        let holder: HtmlElement = canvas.parent_element().ok_or("holder")?.dyn_into()?;
        let s2 = s.clone();
        let h2 = holder.clone();
        let cv = canvas.clone();
        let resize = Closure::<dyn Fn()>::new(move || {
            let r = h2.get_bounding_client_rect();
            if r.width() < 10.0 || r.height() < 10.0 {
                return;
            }
            let (w, hh) = (r.width().floor() as u32, r.height().floor() as u32);
            if cv.width() != w || cv.height() != hh {
                let first = cv.width() == 300 && cv.height() == 150; // Standardgröße
                cv.set_width(w);
                cv.set_height(hh);
                if first {
                    s2.vcall("fit", &[]);
                } else {
                    s2.vcall("invalidate", &[]);
                }
            }
        })
        .into_js_value();
        let ctor: Function = get(&js_sys::global(), "ResizeObserver").dyn_into()?;
        let obs = Reflect::construct(&ctor, &Array::of1(&resize))?;
        mcall(&obs, "observe", &[holder.into()]);
    }

    // ---- Bedienelemente ----
    {
        let list = container.query_selector_all("[data-view]")?;
        for k in 0..list.length() {
            let Some(b) = list.item(k).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
                continue;
            };
            let s2 = s.clone();
            let v = b.get_attribute("data-view").unwrap_or_default();
            listen::<Event>(&b, "click", move |_| {
                s2.vcall("setView", &[v.as_str().into()]);
                let l = s2.lathe.borrow().clone();
                if !none(&l) {
                    mcall(&l, "preset", &[v.as_str().into()]);
                }
            });
        }
    }
    {
        let s2 = s.clone();
        click(
            "sim-fit",
            Box::new(move || {
                s2.vcall("fit", &[]);
                let l = s2.lathe.borrow().clone();
                if !none(&l) {
                    mcall(&l, "preset", &["iso".into()]);
                }
            }),
        )?;
    }
    {
        let s2 = s.clone();
        listen::<Event>(&q("sim-lathe-cut")?, "change", move |e| {
            let l = s2.lathe.borrow().clone();
            if !none(&l) {
                let on = input_of(&e).map(|i| i.checked()).unwrap_or(false);
                let _ = Reflect::set(&l, &"cut".into(), &on.into());
                mcall(&l, "update", &[true.into()]);
            }
        });
    }
    for ev in ["cnc-lathe-changed", "cnc-lathe-tools"] {
        let s2 = s.clone();
        listen::<Event>(&win, ev, move |_| {
            if s2.is("isLathe") {
                s2.rebuild_carve(true, "lathe changed");
            }
        });
    }
    {
        let s2 = s.clone();
        listen::<Event>(&q("sim-rapids")?, "change", move |e| {
            let on = input_of(&e).map(|i| i.checked()).unwrap_or(false);
            s2.vset("showRapids", &on.into());
            s2.vcall("invalidate", &[]);
            let l = s2.lathe.borrow().clone();
            if !none(&l) {
                let _ = Reflect::set(&l, &"showPaths".into(), &get(&s2.view, "showRapids"));
                mcall(&l, "update", &[true.into()]);
            }
        });
    }
    let set_material = {
        let s2 = s.clone();
        Rc::new(move |on: bool| {
            s2.show_material.set(on);
            local_set(KEY_MATERIAL, if on { "1" } else { "0" });
            s2.vset("showMaterial", &on.into());
            s2.vcall("syncMaterial", &[]);
            s2.vcall("invalidate", &[]);
            s2.update_carve_ui(true);
        })
    };
    {
        let f = set_material.clone();
        click("sim-mat-on", Box::new(move || f(true)))?;
        let f = set_material.clone();
        click("sim-mat-off", Box::new(move || f(false)))?;
    }
    {
        let s2 = s.clone();
        listen::<Event>(&q("sim-thick")?, "change", move |e| {
            let v = parse_float(&input_of(&e).map(|i| i.value()).unwrap_or_default());
            s2.thick_override.set(if v > 0.0 { Math::min(160.0, v) } else { 0.0 });
            s2.rebuild_carve(true, "thickness");
        });
    }
    {
        let machine_box: HtmlInputElement = q("sim-machine")?.dyn_into()?;
        s.vset("showMachine", &(local_get(KEY_MACHINE).as_deref() != Some("0")).into());
        machine_box.set_checked(get(&s.view, "showMachine").is_truthy());
        let s2 = s.clone();
        let mb = machine_box.clone();
        listen::<Event>(&machine_box, "change", move |_| {
            s2.vset("showMachine", &mb.checked().into());
            local_set(KEY_MACHINE, if mb.checked() { "1" } else { "0" });
            s2.vcall("invalidate", &[]);
        });
    }
    s.vset("showMaterial", &s.show_material.get().into());
    {
        let s2 = s.clone();
        let cb = Closure::<dyn Fn()>::new(move || s2.update_carve_ui(true)).into_js_value();
        s.vset("onChange", &cb);
    }
    // Warnung angeklickt -> Zeile zeigen, Simulation dorthin
    for id in ["sim-warn-list", "sim-note-list"] {
        let s2 = s.clone();
        listen::<Event>(&q(id)?, "click", move |e| {
            let row = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|t| t.closest("[data-wline]").ok().flatten());
            let (Some(row), Some(p)) = (row, s2.prog()) else { return };
            let line = parse_int(&row.get_attribute("data-wline").unwrap_or_default());
            s2.select_line(line);
            if !s2.live.get() {
                let i = s2.first_move_of_line(&p, line);
                s2.playing.set(false);
                let t = if i < num(&p, "n") { s2.move_end(i) } else { num(&p, "totalTime") };
                s2.seek(t);
            }
            s2.scroll_code_to(line, true);
        });
    }
    // Rohteil, Material-Farbe, Werkzeuge oder Maschinenart geändert -> neu rechnen
    {
        let s2 = s.clone();
        listen::<Event>(&win, "cnc-stock-changed", move |_| s2.rebuild_carve(true, "stock changed"));
    }
    // anderes Material in der Werkzeugleiste: nur das Aussehen tauschen
    {
        let s2 = s.clone();
        listen::<Event>(&doc(), "change", move |e| {
            let id = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .map(|t| t.id())
                .unwrap_or_default();
            if id == "opt-material" {
                s2.set_look();
                s2.vcall("invalidate", &[]);
            }
        });
    }
    {
        let s2 = s.clone();
        let ev = jstr(&get(&s.h.0, "modeEvent"));
        listen::<Event>(&win, &ev, move |_| s2.rebuild_carve(true, "machine mode"));
        let s2 = s.clone();
        listen::<Event>(&win, "cnc-laser-layers-changed", move |_| {
            if s2.is("isLaser") {
                s2.rebuild_carve(true, "laser layers");
            }
        });
        let s2 = s.clone();
        listen::<Event>(&win, "cnc-plasma-changed", move |_| {
            if s2.is("isPlasma") {
                s2.rebuild_carve(true, "plasma cuts");
            }
        });
    }
    {
        let s2 = s.clone();
        click("sim-play", Box::new(move || s2.toggle_play()))?;
        let s2 = s.clone();
        click("sim-start", Box::new(move || s2.seek(0.0)))?;
        let s2 = s.clone();
        click(
            "sim-end",
            Box::new(move || {
                if s2.prog().is_some() {
                    s2.seek(s2.total());
                }
            }),
        )?;
    }
    {
        let s2 = s.clone();
        listen::<Event>(&q("sim-speed")?, "change", move |e| {
            let v = e
                .target()
                .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
                .map(|x| x.value())
                .unwrap_or_default();
            s2.speed.set(parse_float(&v));
        });
        let s2 = s.clone();
        listen::<Event>(&q("sim-slider")?, "input", move |e| {
            let Some(p) = s2.prog() else { return };
            s2.playing.set(false);
            let v = parse_float(&input_of(&e).map(|i| i.value()).unwrap_or_default());
            s2.seek((v / 1000.0) * num(&p, "totalTime"));
        });
    }
    {
        let s2 = s.clone();
        click(
            "sim-ref",
            Box::new(move || {
                s2.h.call("gcodeRef", &[]);
            }),
        )?;
        let s2 = s.clone();
        listen::<Event>(&q("sim-single")?, "change", move |e| {
            s2.single.set(input_of(&e).map(|i| i.checked()).unwrap_or(false))
        });
        let s2 = s.clone();
        listen::<Event>(&q("sim-halt")?, "change", move |e| {
            s2.stop_at_halts.set(input_of(&e).map(|i| i.checked()).unwrap_or(false))
        });
        let s2 = s.clone();
        listen::<Event>(&q("sim-feed")?, "input", move |e| {
            let v = parse_float(&input_of(&e).map(|i| i.value()).unwrap_or_default());
            s2.feed_pct.set(if yes(v) { v } else { 100.0 });
            s2.update_feed();
        });
    }
    for (id, dir) in [("sim-prev", -1.0), ("sim-next", 1.0)] {
        let s2 = s.clone();
        click(
            id,
            Box::new(move || {
                let Some(p) = s2.prog() else { return };
                if s2.live.get() {
                    return;
                }
                s2.playing.set(false);
                let t =
                    s2.h.call("stepLine", &[p, s2.sim_time.get().into(), dir.into()])
                        .as_f64()
                        .unwrap_or(f64::NAN);
                s2.seek(t);
            }),
        )?;
    }
    {
        let s2 = s.clone();
        listen::<Event>(&q("sim-example")?, "change", move |e| {
            let Some(sel) = e.target().and_then(|t| t.dyn_into::<HtmlSelectElement>().ok()) else {
                return;
            };
            let v = sel.value();
            let x = arr(&get(&s2.h.0, "examples"))
                .into_iter()
                .find(|x| get(x, "id").as_string().as_deref() == Some(v.as_str()));
            sel.set_value("");
            let Some(x) = x else { return };
            // läuft ein Job, bleibt seine Anzeige stehen; offene Änderungen nicht stillschweigend verwerfen
            if s2.running() {
                s2.log(&s2.t("stream.alreadyRunning"));
                return;
            }
            if s2.editing.get() {
                s2.show_edit_msg(&s2.t("sim.exEdit"));
                return;
            }
            let id = jstr(&get(&x, "id"));
            let lines: Array = get(&x, "lines").unchecked_into();
            let name = s2.t(&format!("sim.ex.{id}"));
            s2.set_program(lines.slice(0, lines.length()).into(), name.as_str().into(), "example".into());
            s2.log(&s2.tv("sim.exLoaded", &[("name", name.into())]));
        });
    }
    {
        let s2 = s.clone();
        click(
            "sim-to-job",
            Box::new(move || {
                // echter G-Code aus der Zeichnung (die Vorschau kann bei der Drehachse abgewickelt sein)
                if s2.prog().is_some() {
                    s2.h.call("toJob", &[]);
                }
            }),
        )?;
        // Start, Pause, Stopp: dieselben Knöpfe wie in der Job-Leiste
        for (id, target) in [
            ("sim-job-start", "btn-job-start"),
            ("sim-job-pause", "btn-job-pause"),
            ("sim-job-stop", "btn-job-stop"),
        ] {
            click(
                id,
                Box::new(move || {
                    if let Some(b) = doc().get_element_by_id(target).and_then(|b| b.dyn_into::<HtmlElement>().ok()) {
                        b.click();
                    }
                }),
            )?;
        }
        // Fortsetzen ab der Zeile, an der die Simulation gerade steht
        let s2 = s.clone();
        click(
            "sim-job-resume",
            Box::new(move || {
                let run = s2.running();
                let p = match s2.prog() {
                    Some(p) if s2.source_is("job") && !run => p,
                    _ => {
                        s2.log(&s2.t(if run { "stream.alreadyRunning" } else { "res.needJob" }));
                        return;
                    }
                };
                // angeklickte Zeile (G-Code-Liste oder Bahn) hat Vorrang, sonst die Stelle der Simulation
                if s2.hi_line.get() >= 0.0 {
                    s2.h.call("resume", &[s2.hi_line.get().into()]);
                    return;
                }
                let (_, i) = s2.pos(&p, s2.sim_time.get());
                let line = if i >= 0.0 {
                    ix(&get(&p, "line"), i).into()
                } else {
                    JsValue::UNDEFINED
                };
                s2.h.call("resume", &[line]);
            }),
        )?;
    }
    // Dialog „Job fortsetzen“: Simulation an die gewählte Stelle
    {
        let s2 = s.clone();
        listen::<JsValue>(&win, "cnc-sim-seek-line", move |e| {
            let Some(p) = s2.prog() else { return };
            if !s2.source_is("job") || s2.live.get() {
                return;
            }
            let line = num(&detail(&e), "line");
            s2.playing.set(false);
            s2.seek(s2.time_before_line(&p, line));
            s2.scroll_code_to(line, false);
        });
    }

    // G-Code-Liste (nur sichtbare Zeilen werden gebaut -> auch riesige Dateien bleiben flüssig)
    {
        let code = q("sim-code")?;
        let s2 = s.clone();
        listen::<Event>(&code, "scroll", move |_| s2.render_code_list());
        let s2 = s.clone();
        listen::<Event>(&code, "click", move |e| {
            let Some(t) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            if t.tag_name() == "INPUT" {
                return;
            }
            let row = t.closest("[data-line]").ok().flatten();
            let (Some(row), Some(p)) = (row, s2.prog()) else { return };
            let line = parse_int(&row.get_attribute("data-line").unwrap_or_default());
            // Zeilennummer angeklickt: Haltepunkt an/aus
            if t.class_list().contains("sim-ln") && !s2.editing.get() {
                {
                    let mut b = s2.breaks.borrow_mut();
                    if let Some(k) = b.iter().position(|x| *x == line) {
                        b.remove(k);
                    } else {
                        b.push(line);
                    }
                }
                s2.render_code_list();
                return;
            }
            s2.select_line(line);
            if s2.live.get() {
                s2.render_code_list();
                return;
            }
            let i = s2.first_move_of_line(&p, line);
            s2.playing.set(false);
            let t = if i < num(&p, "n") { s2.move_end(i) } else { num(&p, "totalTime") };
            s2.seek(t);
        });
        let s2 = s.clone();
        listen::<Event>(&code, "dblclick", move |e| {
            let row = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|t| t.closest("[data-line]").ok().flatten());
            let Some(row) = row else { return };
            if s2.prog().is_none() {
                return;
            }
            if !s2.editing.get() {
                s2.enter_edit();
            }
            if s2.editing.get() {
                s2.open_input(parse_int(&row.get_attribute("data-line").unwrap_or_default()));
            }
        });
    }

    // ---- Bearbeiten ----
    {
        let s2 = s.clone();
        click(
            "sim-ed-toggle",
            Box::new(move || {
                if s2.editing.get() {
                    s2.leave_edit(true);
                } else {
                    s2.enter_edit();
                }
            }),
        )?;
        let s2 = s.clone();
        click("sim-ed-undo", Box::new(move || s2.undo_redo(true)))?;
        let s2 = s.clone();
        click("sim-ed-redo", Box::new(move || s2.undo_redo(false)))?;
        let s2 = s.clone();
        click(
            "sim-ed-change",
            Box::new(move || {
                if s2.sel_line.get() >= 0.0 {
                    s2.open_input(s2.sel_line.get());
                }
            }),
        )?;
        let s2 = s.clone();
        click("sim-ed-del", Box::new(move || s2.delete_selected()))?;
        let s2 = s.clone();
        listen::<Event>(&q("sim-ed-ins")?, "change", move |e| {
            let Some(sel) = e.target().and_then(|t| t.dyn_into::<HtmlSelectElement>().ok()) else {
                return;
            };
            let v = sel.value();
            sel.set_value("");
            if !v.is_empty() {
                s2.insert_line(&v);
            }
        });
        let s2 = s.clone();
        click("sim-ed-apply", Box::new(move || spawn_local(s2.clone().apply_edit())))?;
        let s2 = s.clone();
        click("sim-ed-cancel", Box::new(move || s2.leave_edit(true)))?;
    }
    // Überschreibungen während der Live-Bearbeitung (gehen wie bisher über setOverride zur Maschine)
    {
        let list = container.query_selector_all("[data-ov]")?;
        for k in 0..list.length() {
            let Some(b) = list.item(k).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
                continue;
            };
            let s2 = s.clone();
            let ov = b.get_attribute("data-ov").unwrap_or_default();
            listen::<Event>(&b, "click", move |_| {
                let (kind, v) = ov.split_once(':').unwrap_or((ov.as_str(), ""));
                let step = parse_int(v);
                let o = get(&s2.mstatus(), "ov");
                let cur = ix(&o, if kind == "feed" { 0.0 } else { 2.0 });
                let to = if step == 100.0 { 100.0 } else { cur + step };
                let pr = s2.h.call("setOverride", &[kind.into(), to.into()]);
                let s3 = s2.clone();
                spawn_local(async move {
                    let Ok(pr) = pr.dyn_into::<Promise>() else { return };
                    if JsFuture::from(pr).await.is_ok() {
                        s3.update_edit_ui();
                    }
                });
            });
        }
    }

    // ---- Job-Ereignisse ----
    {
        let s2 = s.clone();
        listen::<JsValue>(&win, "cnc-job-loaded", move |e| {
            // neuer Job: offene Bearbeitung gehört zum alten Text
            if s2.editing.get() {
                s2.close_edit();
            }
            let d = detail(&e);
            s2.set_program(get(&d, "lines"), get(&d, "label"), "job".into());
        });
        // laufender Job wurde geändert (Live-Bearbeitung): neue Zeilen anzeigen, Kamera und Fortschritt bleiben
        let s2 = s.clone();
        listen::<JsValue>(&win, "cnc-job-patched", move |e| {
            if !s2.source_is("job") {
                return;
            }
            let p = s2.parse_sim(&get(&detail(&e), "lines"), "job");
            *s2.prog.borrow_mut() = p.clone();
            s2.vcall("replaceProgram", &[p.clone()]);
            s2.rebuild_carve(true, "job patched");
            if s2.live.get() || s2.started.get() {
                let cl = num(&s2.stream(), "currentLine");
                s2.sim_time.set(s2.time_before_line(&p, cl));
            }
            s2.update_info();
            s2.apply_time(false, false);
            if s2.live.get() && s2.on_machine() {
                s2.follow_machine();
            }
        });
        let s2 = s.clone();
        listen::<JsValue>(&win, "cnc-job-progress", move |e| {
            let d = detail(&e);
            let running = get(&d, "running").is_truthy();
            let line = num(&d, "line");
            if s2.editing.get() {
                // Job startet während der Bearbeitung: bisher Geändertes passt nicht mehr zu dem, was die Maschine fährt
                if running && !s2.edit_live.get() && s2.source_is("job") {
                    s2.leave_edit(true);
                    let m = s2.t("sim.ed.discardedStart");
                    s2.show_edit_msg(&m);
                    s2.log(&m);
                } else if !running && s2.edit_live.get() {
                    s2.edit_live.set(false); // Job fertig: weiter bearbeiten, „Übernehmen“ lädt dann neu
                }
            }
            let Some(p) = s2.prog().filter(|_| s2.source_is("job")) else {
                s2.update_job_state();
                s2.update_edit_ui();
                return;
            };
            if running && !s2.live.get() {
                s2.live_idx.set(0.0);
                s2.live_at.set(0.0);
                s2.live_rate.set(1.0);
            }
            s2.live.set(running);
            s2.vset("live", &running.into());
            if running && s2.on_machine() {
                // echte Maschine: Puffer-Grenze merken, Position kommt aus dem Statusbericht
                s2.playing.set(false);
                s2.started.set(true);
                s2.live_max_line.set(line);
                s2.follow_machine();
            } else if running || line > 0.0 {
                s2.live_at.set(0.0);
                s2.playing.set(false);
                s2.started.set(true);
                s2.sim_time.set(s2.time_before_line(&p, line));
                s2.apply_time(!s2.editing.get(), false);
            }
            s2.update_job_state();
            s2.update_edit_ui();
        });
        let s2 = s.clone();
        let ev = jstr(&get(&s.h.0, "machineEvent"));
        listen::<JsValue>(&win, &ev, move |e| {
            let ty = get(&detail(&e), "type");
            if ty.as_string().as_deref() == Some("status") && s2.live.get() && s2.on_machine() {
                s2.follow_machine();
            }
        });
    }

    {
        let s2 = s.clone();
        let f = set_measure.clone();
        listen::<KeyboardEvent>(&win, "keydown", move |e| {
            let active = doc()
                .get_element_by_id("tab-sim")
                .map(|t| t.class_list().contains("active"))
                .unwrap_or(false);
            if !active {
                return;
            }
            if let Some(t) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) {
                let tag = t.tag_name();
                if tag == "INPUT" || tag == "SELECT" || tag == "TEXTAREA" {
                    return;
                }
            }
            let Some(p) = s2.prog() else { return };
            if s2.editing.get() && s2.edit_key(&e) {
                e.prevent_default();
                return;
            }
            let k = e.key();
            if k == "Escape" && get(&s2.view, "measuring").is_truthy() {
                f(false);
                e.prevent_default();
                return;
            }
            if k == " " {
                s2.toggle_play();
                e.prevent_default();
            } else if k == "Home" {
                s2.seek(0.0);
                e.prevent_default();
            } else if k == "End" {
                s2.seek(num(&p, "totalTime"));
                e.prevent_default();
            } else if k == "ArrowRight" || k == "ArrowLeft" {
                let (_, cur) = s2.pos(&p, s2.sim_time.get());
                let step = if k == "ArrowRight" { 1.0 } else { -1.0 };
                let ni = Math::max(0.0, Math::min(num(&p, "n") - 1.0, cur + step));
                s2.playing.set(false);
                s2.seek(ix(&get(&p, "t0"), ni) + ix(&get(&p, "dur"), ni));
                e.prevent_default();
            }
        });
    }

    {
        let s2 = s.clone();
        listen::<Event>(&win, "cnc-language-changed", move |_| {
            s2.render_code_list();
            s2.update_info();
            s2.update_ui();
            s2.update_job_state();
            s2.update_edit_ui();
            s2.update_carve_ui(true);
        });
        let s2 = s.clone();
        listen::<Event>(&win, "cnc-redraw", move |_| {
            let b = s2.h.call("bed", &[]);
            s2.vcall("setBed", &[get(&b, "w"), get(&b, "h")]);
        });
    }

    let b = s.h.call("bed", &[]);
    s.vcall("setBed", &[get(&b, "w"), get(&b, "h")]);
    s.update_info();
    s.update_ui();
    s.update_job_state();
    s.update_edit_ui();
    s.update_carve_ui(true);
    s.next_tick();

    // für main.ts: neues Programm zeigen; und ob die Simulation gerade einem Job folgt (Spur beim Entwickeln)
    let api = js_sys::Object::new();
    {
        let s2 = s.clone();
        let f = Closure::<dyn Fn(JsValue, JsValue, JsValue)>::new(move |lines, name, src: JsValue| {
            s2.set_program(lines, name, jstr(&src));
        })
        .into_js_value();
        let _ = Reflect::set(&api, &"setProgram".into(), &f);
        let s2 = s.clone();
        let f = Closure::<dyn Fn() -> bool>::new(move || s2.live.get()).into_js_value();
        let _ = Reflect::set(&api, &"isLive".into(), &f);
    }
    Ok(api.into())
}
